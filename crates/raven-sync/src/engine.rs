//! A lógica de sincronização sem interface: carimbos das seções, uma
//! rodada contra o Drive e o que aplicar neste computador.
//!
//! # Como usar
//!
//! O Raven guarda um [`SyncState`] (serde) junto das configurações, o
//! refresh token selado com a chave local e, se houver senha de
//! sincronização, um [`StoredKey`](crate::crypto::StoredKey).
//!
//! 1. Login: [`crate::oauth::sign_in`]; guarde o refresh token selado e
//!    chame [`SyncState::reset`] (o que está sincronizado vence as
//!    configurações não tocadas deste computador).
//! 2. A cada poucos segundos, [`SyncState::notice_changes`] com as seções
//!    atuais; `true` = algo mudou aqui (comece a contar o [`DEBOUNCE`]).
//! 3. Quando [`due`] disser, rode [`SyncState::sync`] (bloqueante, em
//!    `spawn_blocking`) e aplique [`Outcome::apply`]. Se o jeito de aplicar
//!    transformar os dados, chame [`SyncState::rehash`] com o resultado.
//! 4. [`Outcome::locked`]: os segredos foram selados com uma senha definida
//!    em outro computador; peça a senha e chame [`SyncState::unlock`].
//! 5. Senha nova: [`SyncKey::create`] e [`SyncState::password_set`], depois
//!    sincronize logo.
//! 6. Sair: [`sign_out`]; apagar os dados: [`delete_remote`].

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::crypto::{self, SecretMap, SyncKey, extract_secrets, section_prefix};
use crate::drive::{Drive, DriveUrls};
use crate::error::Result;
use crate::oauth::{self, Client, Endpoints};
use crate::payload::{self, Document, FILE_NAME, Merged, Secrets, Section, fingerprint};

/// Uma mudança espera este tempo por outras antes de ser enviada.
pub const DEBOUNCE: Duration = Duration::from_secs(5);
/// Mudanças feitas em outros computadores são buscadas com esta frequência.
pub const PULL_EVERY: Duration = Duration::from_secs(15 * 60);
/// Depois de uma falha, tenta de novo após este tempo.
pub const RETRY: Duration = Duration::from_secs(60);
/// Id do carimbo dos segredos em [`SyncState::stamps`].
pub const SECRETS: &str = "secrets";

/// Se é hora de sincronizar. `since_try`: tempo desde a última tentativa
/// (`None` = nunca, sincroniza já); `dirty_for`: há quanto tempo algo mudou
/// aqui sem ser enviado; `failed`: a última tentativa falhou.
pub fn due(since_try: Option<Duration>, dirty_for: Option<Duration>, failed: bool) -> bool {
    let Some(since) = since_try else {
        return true;
    };
    let dirty = dirty_for.is_some_and(|d| d >= DEBOUNCE && (!failed || since >= RETRY));
    dirty || since >= PULL_EVERY
}

/// Para onde vai a sincronização; os testes apontam para servidores locais.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Service {
    pub endpoints: Endpoints,
    pub client: Client,
    pub drive: DriveUrls,
}

impl Service {
    /// Os servidores do Google com o cliente dado.
    pub fn google(client: Client) -> Self {
        Self {
            client,
            ..Default::default()
        }
    }

    fn drive(&self, refresh_token: &str) -> Result<Drive> {
        let access = oauth::access_token(&self.endpoints, &self.client, refresh_token)?;
        Ok(Drive::new(self.drive.clone(), &access))
    }
}

/// Quando uma seção mudou aqui e como ela era então.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Stamp {
    /// Unix ms; 0 = não mudou desde o login aqui.
    pub updated: u64,
    pub hash: u64,
}

/// O estado da sincronização guardado com as configurações (nunca sincronizado).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SyncState {
    /// Por id de seção (e [`SECRETS`]).
    pub stamps: BTreeMap<String, Stamp>,
    /// O id do arquivo no Drive da última sincronização.
    pub file_id: String,
    pub version: u64,
    /// Unix ms da última sincronização bem-sucedida.
    pub last_sync: u64,
    /// Este computador, como aparece no arquivo sincronizado.
    pub device: String,
}

/// As seções deste computador para uma rodada.
#[derive(Debug, Clone, Copy)]
pub struct Local<'a> {
    /// Só as seções que este computador sincroniza, completas (com os
    /// segredos: eles nunca são enviados abertos).
    pub sections: &'a BTreeMap<String, Value>,
    /// Sincronizar tokens e chaves (selados com a senha).
    pub sync_secrets: bool,
    /// A chave da senha de sincronização, se já foi definida ou aberta aqui.
    pub key: Option<&'a SyncKey>,
}

/// O que uma rodada trouxe.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outcome {
    /// Seções para aplicar aqui, completas (segredos preenchidos).
    pub apply: BTreeMap<String, Value>,
    /// Os segredos sincronizados abertos nesta rodada (já postos em `apply`).
    pub secrets: Option<SecretMap>,
    /// Segredos que precisam da senha definida em outro computador: guarde
    /// e chame [`SyncState::unlock`].
    pub locked: Option<Secrets>,
    pub uploaded: bool,
    pub version: u64,
}

impl Outcome {
    pub fn needs_password(&self) -> bool {
        self.locked.is_some()
    }
}

/// O que [`SyncState::unlock`] devolve.
#[derive(Debug, Clone, PartialEq)]
pub struct Unlocked {
    /// Guarde com [`SyncKey::store`].
    pub key: SyncKey,
    /// Seções cujos segredos mudaram, para aplicar.
    pub apply: BTreeMap<String, Value>,
}

/// Todos os segredos das seções, por "/seção/ponteiro".
pub fn all_secrets(sections: &BTreeMap<String, Value>) -> SecretMap {
    let mut all = SecretMap::new();
    for (id, data) in sections {
        let mut v = data.clone();
        crypto::split_secrets(&mut v, &section_prefix(id), &mut all);
    }
    all
}

pub fn secrets_fingerprint(map: &SecretMap) -> u64 {
    fingerprint(&serde_json::to_value(map).unwrap_or(Value::Null))
}

impl SyncState {
    pub fn new(device: &str) -> Self {
        Self {
            device: device.to_owned(),
            ..Default::default()
        }
    }

    /// Recomeça depois de um login: o que está sincronizado vence o que
    /// não foi tocado aqui. Mantém o nome do computador.
    pub fn reset(&mut self) {
        let device = std::mem::take(&mut self.device);
        *self = Self::new(&device);
    }

    /// Carimba as seções que mudaram desde a última olhada; `true` se
    /// alguma mudou (comece a contar o [`DEBOUNCE`]). Na primeira olhada
    /// depois do login a seção fica com hora 0: a idade dela é desconhecida.
    pub fn notice_changes(&mut self, local: &Local, now: u64) -> bool {
        let mut changed = false;
        let mut seen = |id: &str, hash: u64| match self.stamps.get_mut(id) {
            None => {
                self.stamps
                    .insert(id.to_owned(), Stamp { updated: 0, hash });
            }
            Some(st) if st.hash != hash => {
                *st = Stamp { updated: now, hash };
                changed = true;
            }
            Some(_) => {}
        };
        for (id, data) in local.sections {
            seen(id, fingerprint(data));
        }
        if local.sync_secrets {
            seen(SECRETS, secrets_fingerprint(&all_secrets(local.sections)));
        }
        changed
    }

    /// Depois de aplicar uma seção de um jeito que a transforma, guarda o
    /// resultado para ele não contar como mudança feita aqui.
    pub fn rehash(&mut self, id: &str, applied: &Value) {
        if let Some(st) = self.stamps.get_mut(id) {
            st.hash = fingerprint(applied);
        }
    }

    fn stamp(&self, id: &str) -> u64 {
        self.stamps.get(id).map_or(0, |s| s.updated)
    }

    /// Uma rodada: baixa o arquivo, mescla, envia o que é mais novo aqui e
    /// diz o que aplicar. Bloqueante.
    pub fn sync(
        &mut self,
        service: &Service,
        refresh_token: &str,
        local: &Local,
        now: u64,
    ) -> Result<Outcome> {
        self.notice_changes(local, now);
        if self.device.is_empty() {
            self.device = device_name();
        }
        let sections: BTreeMap<String, Section> = local
            .sections
            .iter()
            .map(|(id, data)| {
                let (clean, _) = extract_secrets(data);
                let updated = self.stamp(id);
                (
                    id.clone(),
                    Section {
                        updated,
                        data: clean,
                    },
                )
            })
            .collect();
        let local_secrets = match local.key {
            Some(k) if local.sync_secrets => Some(Secrets::seal(
                &all_secrets(local.sections),
                &k.key,
                &k.kdf,
                self.stamp(SECRETS),
            )),
            _ => None,
        };
        let r = round(
            service,
            refresh_token,
            &self.file_id,
            &sections,
            local_secrets.as_ref(),
            &self.device,
            now,
        )?;
        self.file_id = r.file_id;
        self.version = r.merged.doc.version;
        self.last_sync = now;
        Ok(self.take(local, r.merged, r.uploaded))
    }

    /// Calcula o que aplicar aqui do que a mesclagem trouxe.
    fn take(&mut self, local: &Local, merged: Merged, uploaded: bool) -> Outcome {
        let mut out = Outcome {
            uploaded,
            version: merged.doc.version,
            ..Default::default()
        };
        // Os segredos primeiro, para as seções recebê-los.
        if let Some(s) = merged.take_secrets.filter(|_| local.sync_secrets) {
            match local.key.map(|k| s.open(&k.key)) {
                Some(Ok(map)) => out.secrets = Some(map),
                _ => out.locked = Some(s),
            }
        }
        let mut current = local.sections.clone();
        for (id, section) in merged.take {
            let Some(mine) = local.sections.get(&id) else {
                continue;
            };
            let prefix = section_prefix(&id);
            let mut data = section.data;
            if let Some(map) = &out.secrets {
                crypto::fill_secrets(&mut data, &prefix, map);
            }
            // Os segredos deste computador ficam onde o sincronizado veio vazio.
            crypto::insert_secrets(&mut data, &extract_secrets(mine).1);
            self.stamps.insert(
                id.clone(),
                Stamp {
                    updated: section.updated,
                    hash: fingerprint(&data),
                },
            );
            current.insert(id.clone(), data.clone());
            out.apply.insert(id, data);
        }
        if let Some(map) = &out.secrets {
            let updated = merged.doc.secrets.as_ref().map_or(0, |s| s.updated);
            self.secrets_taken(&mut current, map, updated, &mut out.apply);
        }
        out
    }

    /// Põe `map` nas seções; carimba as que mudaram e os segredos.
    fn secrets_taken(
        &mut self,
        current: &mut BTreeMap<String, Value>,
        map: &SecretMap,
        updated: u64,
        apply: &mut BTreeMap<String, Value>,
    ) {
        for (id, data) in current.iter_mut() {
            if crypto::replace_secrets(data, &section_prefix(id), map) {
                self.rehash(id, data);
                apply.insert(id.clone(), data.clone());
            }
        }
        let hash = secrets_fingerprint(&all_secrets(current));
        self.stamps.insert(SECRETS.into(), Stamp { updated, hash });
    }

    /// Abre segredos travados ([`Outcome::locked`]) com a senha definida em
    /// outro computador. Lento (Argon2id): rode fora da thread da UI.
    pub fn unlock(
        &mut self,
        locked: &Secrets,
        password: &str,
        sections: &BTreeMap<String, Value>,
    ) -> Result<Unlocked> {
        let key = SyncKey {
            key: locked.kdf.derive(password)?,
            kdf: locked.kdf.clone(),
        };
        let map = locked.open(&key.key)?;
        let mut current = sections.clone();
        let mut apply = BTreeMap::new();
        self.secrets_taken(&mut current, &map, locked.updated, &mut apply);
        Ok(Unlocked { key, apply })
    }

    /// A senha foi definida (ou trocada) aqui: os segredos, selados com a
    /// chave nova, precisam subir. Sincronize logo depois.
    pub fn password_set(&mut self, sections: &BTreeMap<String, Value>, now: u64) {
        let hash = secrets_fingerprint(&all_secrets(sections));
        self.stamps
            .insert(SECRETS.into(), Stamp { updated: now, hash });
    }
}

/// O resultado de [`round`].
#[derive(Debug, Clone)]
pub struct Round {
    pub merged: Merged,
    pub file_id: String,
    pub uploaded: bool,
}

/// A rodada de baixo nível: baixa o documento (pelo `file_id` ou buscando),
/// mescla e envia se algo aqui for mais novo.
pub fn round(
    service: &Service,
    refresh_token: &str,
    file_id: &str,
    local: &BTreeMap<String, Section>,
    local_secrets: Option<&Secrets>,
    device: &str,
    now: u64,
) -> Result<Round> {
    let drive = service.drive(refresh_token)?;
    let mut file_id = file_id.to_owned();
    let mut text = None;
    if !file_id.is_empty() {
        text = drive.download(&file_id)?;
    }
    if text.is_none() {
        file_id = drive.find(FILE_NAME)?.unwrap_or_default();
        if !file_id.is_empty() {
            text = drive.download(&file_id)?;
        }
    }
    let remote = text.as_deref().map(Document::parse).transpose()?;
    let merged = payload::merge(local, local_secrets, remote.as_ref(), device, now);
    let mut uploaded = false;
    if merged.upload {
        let body = serde_json::to_string_pretty(&merged.doc).expect("documento em JSON");
        file_id = drive.save(&file_id, FILE_NAME, &body)?;
        uploaded = true;
    }
    Ok(Round {
        merged,
        file_id,
        uploaded,
    })
}

/// Apaga o arquivo sincronizado do Drive ("Apagar dados sincronizados").
pub fn delete_remote(service: &Service, refresh_token: &str) -> Result<()> {
    service.drive(refresh_token)?.delete_all(FILE_NAME)
}

/// Encerra o acesso no Google (melhor esforço: a página da conta também
/// lista o Raven). O chamador apaga o token selado e o [`SyncState`].
pub fn sign_out(service: &Service, refresh_token: &str) -> Result<()> {
    oauth::revoke(&service.endpoints, refresh_token)
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Um nome para este computador no arquivo sincronizado.
pub fn device_name() -> String {
    let host = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|s| s.trim().to_owned())
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "computador".into());
    format!("{host}-{}", crypto::base64url(&crypto::random::<4>()))
}
