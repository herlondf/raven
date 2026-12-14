//! O documento sincronizado: configurações em seções, cada uma com a hora
//! da última mudança, e os segredos selados com a senha de sincronização.
//! A mesclagem fica com a cópia mais nova de cada seção (a última escrita
//! vence, por seção).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::crypto::{self, Kdf, Key, Sealed, SecretMap};
use crate::error::{Result, SyncError};

/// Versão do formato do documento; um formato mais novo não é tocado.
pub const FORMAT: u32 = 1;
/// Nome do arquivo na pasta de app do Drive.
pub const FILE_NAME: &str = "raven-settings.json";

/// Uma parte das configurações e quando mudou por último (Unix ms).
/// `updated == 0`: não mudou neste computador desde o login.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Section {
    pub updated: u64,
    pub data: Value,
}

/// Tokens e chaves, selados com a chave derivada da senha de sincronização.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Secrets {
    pub updated: u64,
    pub kdf: Kdf,
    pub sealed: Sealed,
}

impl Secrets {
    pub fn seal(map: &SecretMap, key: &Key, kdf: &Kdf, updated: u64) -> Self {
        let plain = serde_json::to_vec(map).expect("um mapa de strings");
        Self {
            updated,
            kdf: kdf.clone(),
            sealed: crypto::seal(key, &plain),
        }
    }

    /// Abre com a chave; [`SyncError::SenhaErrada`] se não for a dela.
    pub fn open(&self, key: &Key) -> Result<SecretMap> {
        let plain = crypto::open(key, &self.sealed)?;
        serde_json::from_slice(&plain)
            .map_err(|_| SyncError::Danificado("segredos ilegíveis".into()))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Document {
    pub format: u32,
    /// Cresce um a cada envio.
    pub version: u64,
    /// O computador que enviou por último.
    pub device: String,
    pub updated: u64,
    pub sections: BTreeMap<String, Section>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secrets: Option<Secrets>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            format: FORMAT,
            version: 0,
            device: String::new(),
            updated: 0,
            sections: BTreeMap::new(),
            secrets: None,
        }
    }
}

impl Document {
    /// Lê o documento; recusa formatos mais novos que [`FORMAT`].
    pub fn parse(text: &str) -> Result<Self> {
        let doc: Self =
            serde_json::from_str(text).map_err(|e| SyncError::Danificado(e.to_string()))?;
        if doc.format > FORMAT {
            return Err(SyncError::FormatoNovo);
        }
        Ok(doc)
    }
}

/// O resultado de mesclar as seções deste computador com as sincronizadas.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Merged {
    /// O que enviar.
    pub doc: Document,
    /// Seções mais novas de outro lugar, para aplicar aqui.
    pub take: BTreeMap<String, Section>,
    /// Segredos mais novos de outro lugar.
    pub take_secrets: Option<Secrets>,
    /// Algo aqui é mais novo: `doc` precisa ser enviado.
    pub upload: bool,
}

/// Seções que chegam mesmo sem existir aqui: os workspaces da pasta do Raven
/// (`ws:<pasta>`). Um workspace criado em outro computador aparece neste.
pub const ADOPT_PREFIX: &str = "ws:";

/// Mescla por seção: a cópia mais nova vence. `local` tem as seções que
/// este computador sincroniza; seções sincronizadas que ele não sincroniza
/// ficam intactas.
pub fn merge(
    local: &BTreeMap<String, Section>,
    local_secrets: Option<&Secrets>,
    remote: Option<&Document>,
    device: &str,
    now: u64,
) -> Merged {
    let mut doc = remote.cloned().unwrap_or_default();
    let mut out = Merged::default();
    // Hora 0 = "não mudou desde o login aqui": num computador novo, a
    // cópia sincronizada vence.
    for (id, mine) in local {
        match doc.sections.get(id) {
            Some(theirs)
                if theirs.updated > mine.updated
                    || (mine.updated == 0 && theirs.data != mine.data) =>
            {
                out.take.insert(id.clone(), theirs.clone());
            }
            Some(theirs) if theirs.updated == mine.updated => {}
            _ => {
                doc.sections.insert(id.clone(), mine.clone());
                out.upload = true;
            }
        }
    }
    for (id, theirs) in &doc.sections {
        if id.starts_with(ADOPT_PREFIX) && !local.contains_key(id) {
            out.take.insert(id.clone(), theirs.clone());
        }
    }
    match (local_secrets, &doc.secrets) {
        (Some(mine), Some(theirs))
            if theirs.updated > mine.updated
                || (mine.updated == 0 && theirs.sealed != mine.sealed) =>
        {
            out.take_secrets = Some(theirs.clone());
        }
        (Some(mine), Some(theirs)) if theirs.updated == mine.updated => {}
        (Some(mine), _) => {
            doc.secrets = Some(mine.clone());
            out.upload = true;
        }
        (None, Some(theirs)) => out.take_secrets = Some(theirs.clone()),
        (None, None) => {}
    }
    if remote.is_none() {
        out.upload = true;
    }
    if out.upload {
        doc.format = FORMAT;
        doc.version = remote.map_or(0, |r| r.version) + 1;
        doc.device = device.to_owned();
        doc.updated = now;
    }
    out.doc = doc;
    out
}

/// Os ids das seções dos segredos de `map` (chaves "/seção/ponteiro").
pub fn secret_sections(map: &SecretMap) -> BTreeSet<String> {
    map.keys()
        .filter_map(|k| k.strip_prefix('/')?.split('/').next())
        .map(|s| s.replace("~1", "/").replace("~0", "~"))
        .collect()
}

/// Uma impressão digital de um valor de configuração que não depende da
/// ordem das chaves: SHA-256 do JSON canônico (chaves ordenadas).
pub fn fingerprint(value: &Value) -> u64 {
    use sha2::{Digest, Sha256};
    let mut text = String::new();
    canonical(value, &mut text);
    let digest = Sha256::digest(text.as_bytes());
    u64::from_le_bytes(digest[..8].try_into().expect("8 bytes"))
}

/// O JSON canônico de `v`: chaves de objetos em ordem.
pub fn canonical(v: &Value, out: &mut String) {
    match v {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for k in keys {
                out.push_str(&Value::String(k.clone()).to_string());
                out.push(':');
                canonical(&map[k], out);
                out.push(',');
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for i in items {
                canonical(i, out);
                out.push(',');
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}
