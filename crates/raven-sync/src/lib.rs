//! As configurações do Raven no Google Drive do próprio usuário: login
//! ([`oauth`]), a pasta de app oculta ([`drive`]), o documento sincronizado
//! e sua mesclagem ([`payload`]), a criptografia dos segredos ([`crypto`])
//! e a lógica de uma rodada ([`engine`]). Não há servidor do Raven: o
//! arquivo fica no Drive do usuário.
//!
//! A API é síncrona (reqwest bloqueante): no Raven, chame de dentro de
//! `tokio::task::spawn_blocking`. Nada aqui cria threads.

pub mod crypto;
pub mod drive;
pub mod engine;
pub mod error;
mod http;
pub mod oauth;
pub mod payload;
#[cfg(test)]
mod tests;

pub use crypto::{Kdf, Key, Sealed, SecretMap, StoredKey, SyncKey};
pub use engine::{
    DEBOUNCE, Local, Outcome, PULL_EVERY, RETRY, Service, Stamp, SyncState, Unlocked, due,
};
pub use error::{Result, SyncError};
pub use oauth::{Client, Endpoints, SignedIn};
pub use payload::fingerprint;
