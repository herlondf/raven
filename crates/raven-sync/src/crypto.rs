//! Criptografia dos segredos sincronizados: chave derivada da senha de
//! sincronização com Argon2id e XChaCha20-Poly1305 para selar os dados.
//! Também a chave local (`sync.key`), que sela o refresh token e a chave
//! derivada no arquivo de configurações, e a separação dos segredos
//! (tokens, senhas, chaves de API) das seções.

use std::collections::BTreeMap;
use std::path::Path;

use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Result, SyncError};

pub const KEY_LEN: usize = 32;
pub type Key = [u8; KEY_LEN];
/// Tamanho mínimo da senha de sincronização.
pub const MIN_PASSWORD: usize = 8;
/// Nome do arquivo da chave local.
pub const LOCAL_KEY_FILE: &str = "sync.key";

/// Segredos por ponteiro JSON ("/ai/providers/0/api_key").
pub type SecretMap = BTreeMap<String, String>;

/// Como a chave é derivada da senha; vai junto dos dados para que outro
/// computador derive a mesma chave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kdf {
    pub algorithm: String,
    /// Base64.
    pub salt: String,
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl Kdf {
    /// Parâmetros novos com sal aleatório (64 MiB, 3 passadas, 1 via).
    pub fn new() -> Self {
        Self::with_cost(64 * 1024, 3)
    }

    /// Parâmetros com sal aleatório e o custo dado (baratos nos testes).
    pub fn with_cost(memory_kib: u32, iterations: u32) -> Self {
        Self {
            algorithm: "argon2id".into(),
            salt: STANDARD.encode(random::<16>()),
            memory_kib,
            iterations,
            parallelism: 1,
        }
    }

    /// Deriva a chave da senha (lento de propósito: rode fora da thread da UI).
    pub fn derive(&self, password: &str) -> Result<Key> {
        if self.algorithm != "argon2id" {
            return Err(SyncError::Cripto(format!(
                "derivação de chave desconhecida \"{}\"",
                self.algorithm
            )));
        }
        let salt = STANDARD
            .decode(&self.salt)
            .map_err(|_| SyncError::Cripto("parâmetros da chave danificados".into()))?;
        let params = Params::new(
            self.memory_kib,
            self.iterations,
            self.parallelism,
            Some(KEY_LEN),
        )
        .map_err(|e| SyncError::Cripto(e.to_string()))?;
        let mut key = [0; KEY_LEN];
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(password.as_bytes(), &salt, &mut key)
            .map_err(|e| SyncError::Cripto(e.to_string()))?;
        Ok(key)
    }
}

impl Default for Kdf {
    fn default() -> Self {
        Self::new()
    }
}

/// Recusa senhas curtas demais.
pub fn check_password(password: &str) -> Result<()> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(SyncError::SenhaCurta(MIN_PASSWORD));
    }
    Ok(())
}

/// Dados cifrados: nonce aleatório e texto cifrado com a tag (base64).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sealed {
    pub nonce: String,
    pub data: String,
}

pub fn seal(key: &Key, plain: &[u8]) -> Sealed {
    let cipher = XChaCha20Poly1305::new(key.into());
    let nonce = random::<24>();
    let data = cipher
        .encrypt(XNonce::from_slice(&nonce), plain)
        .expect("cifrar um buffer em memória");
    Sealed {
        nonce: STANDARD.encode(nonce),
        data: STANDARD.encode(data),
    }
}

/// Os dados abertos, ou [`SyncError::SenhaErrada`] quando a chave está
/// errada ou os dados estão danificados.
pub fn open(key: &Key, sealed: &Sealed) -> Result<Vec<u8>> {
    let nonce = STANDARD
        .decode(&sealed.nonce)
        .map_err(|_| SyncError::SenhaErrada)?;
    let data = STANDARD
        .decode(&sealed.data)
        .map_err(|_| SyncError::SenhaErrada)?;
    if nonce.len() != 24 {
        return Err(SyncError::SenhaErrada);
    }
    XChaCha20Poly1305::new(key.into())
        .decrypt(XNonce::from_slice(&nonce), data.as_slice())
        .map_err(|_| SyncError::SenhaErrada)
}

/// Bytes aleatórios do sistema operacional.
pub fn random<const N: usize>() -> [u8; N] {
    let mut out = [0; N];
    getrandom::fill(&mut out).expect("o sistema não forneceu bytes aleatórios");
    out
}

/// Base64 URL-safe sem padding (PKCE, `state`).
pub fn base64url(data: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(data)
}

pub fn key_from_base64(text: &str) -> Option<Key> {
    STANDARD.decode(text).ok()?.try_into().ok()
}

pub fn key_to_base64(key: &Key) -> String {
    STANDARD.encode(key)
}

// ----- Chave local -----

/// Chave aleatória guardada em `sync.key` na pasta de dados (legível só
/// pelo usuário). Sela o refresh token e a chave de sincronização no arquivo
/// de configurações, para que copiar só esse arquivo não os revele.
pub fn local_key(dir: &Path) -> Result<Key> {
    let path = dir.join(LOCAL_KEY_FILE);
    if let Ok(text) = std::fs::read_to_string(&path)
        && let Some(key) = key_from_base64(text.trim())
    {
        return Ok(key);
    }
    std::fs::create_dir_all(dir).map_err(|e| SyncError::Arquivo(e.to_string()))?;
    let key: Key = random();
    write_private(&path, key_to_base64(&key).as_bytes())
        .map_err(|e| SyncError::Arquivo(e.to_string()))?;
    Ok(key)
}

fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)?.write_all(data)
}

/// Sela um texto (o refresh token) com a chave local.
pub fn seal_text(local: &Key, text: &str) -> Sealed {
    seal(local, text.as_bytes())
}

pub fn open_text(local: &Key, sealed: &Sealed) -> Option<String> {
    open(local, sealed)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
}

/// A chave derivada da senha e seus parâmetros.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncKey {
    pub kdf: Kdf,
    pub key: Key,
}

/// A chave de sincronização como fica no arquivo de configurações: selada
/// com a chave local.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredKey {
    pub kdf: Kdf,
    pub sealed: Sealed,
}

impl SyncKey {
    /// Uma senha nova (mínimo [`MIN_PASSWORD`] caracteres) com sal novo.
    pub fn create(password: &str) -> Result<Self> {
        Self::create_with(password, Kdf::new())
    }

    /// Como [`SyncKey::create`], com os parâmetros dados.
    pub fn create_with(password: &str, kdf: Kdf) -> Result<Self> {
        check_password(password)?;
        let key = kdf.derive(password)?;
        Ok(Self { kdf, key })
    }

    pub fn store(&self, local: &Key) -> StoredKey {
        StoredKey {
            kdf: self.kdf.clone(),
            sealed: seal(local, &self.key),
        }
    }
}

impl StoredKey {
    pub fn open(&self, local: &Key) -> Option<SyncKey> {
        let key = open(local, &self.sealed).ok()?.try_into().ok()?;
        Some(SyncKey {
            kdf: self.kdf.clone(),
            key,
        })
    }
}

// ----- Segredos nas seções -----

/// Se um campo guarda um segredo (tokens, senhas, chaves de API). Caminhos
/// de arquivos de chave (`ssh_key`, `signing_key`) não são segredos.
pub fn is_secret_key(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    if matches!(n.as_str(), "ssh_key" | "signing_key" | "extra_keys") {
        return false;
    }
    matches!(
        n.as_str(),
        "token" | "password" | "secret" | "key" | "api_key" | "apikey"
    ) || n.ends_with("_token")
        || n.ends_with("_secret")
        || n.ends_with("_password")
        || n.ends_with("_key")
}

/// Tira os segredos de uma seção: devolve o JSON com string vazia no lugar
/// de cada segredo e os segredos por ponteiro JSON relativo à seção.
pub fn extract_secrets(section: &Value) -> (Value, SecretMap) {
    let mut v = section.clone();
    let mut map = SecretMap::new();
    split_secrets(&mut v, "", &mut map);
    (v, map)
}

/// Põe de volta os segredos de `secrets` (ponteiros relativos à seção),
/// só onde `section` tem string vazia.
pub fn insert_secrets(section: &mut Value, secrets: &SecretMap) {
    fill_secrets(section, "", secrets);
}

/// Move cada segredo não vazio de `value` para `out`, com a chave
/// `prefix` + seu ponteiro JSON, deixando string vazia no lugar.
pub fn split_secrets(value: &mut Value, prefix: &str, out: &mut SecretMap) {
    match value {
        Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                let path = format!("{prefix}/{}", escape(k));
                match v {
                    Value::String(s) if is_secret_key(k) => {
                        if !s.is_empty() {
                            out.insert(path, std::mem::take(s));
                        }
                    }
                    _ => split_secrets(v, &path, out),
                }
            }
        }
        Value::Array(items) => {
            for (i, v) in items.iter_mut().enumerate() {
                split_secrets(v, &format!("{prefix}/{i}"), out);
            }
        }
        _ => {}
    }
}

/// Põe em `value` os segredos cujas chaves começam com `prefix` (só onde
/// `value` tem string vazia).
pub fn fill_secrets(value: &mut Value, prefix: &str, secrets: &SecretMap) {
    for (path, secret) in secrets {
        let Some(rel) = path.strip_prefix(prefix) else {
            continue;
        };
        if !rel.starts_with('/') {
            continue;
        }
        if let Some(Value::String(s)) = value.pointer_mut(rel)
            && s.is_empty()
        {
            *s = secret.clone();
        }
    }
}

/// Troca em `value` os segredos de `prefix` que diferem; `true` se mudou.
pub fn replace_secrets(value: &mut Value, prefix: &str, secrets: &SecretMap) -> bool {
    let mut changed = false;
    for (path, secret) in secrets {
        if let Some(rel) = path.strip_prefix(prefix)
            && rel.starts_with('/')
            && let Some(Value::String(old)) = value.pointer_mut(rel)
            && old != secret
        {
            *old = secret.clone();
            changed = true;
        }
    }
    changed
}

fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

/// Escapa o id de uma seção para usar como prefixo de ponteiro.
pub fn section_prefix(id: &str) -> String {
    format!("/{}", escape(id))
}
