//! As poucas chamadas HTTP do login e do Drive (reqwest bloqueante), com
//! erros legíveis.

use std::time::Duration;

use reqwest::blocking::{Client, RequestBuilder};
use serde_json::Value;

use crate::error::{Result, SyncError};

fn client(url: &str) -> Result<Client> {
    let mut b = Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("raven-sync");
    // Servidores locais (testes) não passam por proxy.
    if url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost") {
        b = b.no_proxy();
    }
    b.build().map_err(|e| SyncError::Rede(e.to_string()))
}

/// O que voltou: status e corpo.
#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    pub text: String,
}

impl Reply {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn json(&self) -> Result<Value> {
        serde_json::from_str(&self.text).map_err(|_| SyncError::RespostaInvalida)
    }

    /// A resposta quando a chamada deu certo; senão, um erro legível.
    pub fn checked(self) -> Result<Reply> {
        if self.ok() {
            Ok(self)
        } else {
            Err(error(&self))
        }
    }
}

fn error(reply: &Reply) -> SyncError {
    let body: Value = serde_json::from_str(&reply.text).unwrap_or(Value::Null);
    let detalhe = body
        .pointer("/error/message")
        .or_else(|| body.get("error_description"))
        .or_else(|| body.get("error"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    match reply.status {
        403 if detalhe.contains("insufficient authentication scopes")
            || detalhe.contains("insufficientPermissions") =>
        {
            SyncError::SemDrive
        }
        400 if body.get("error").and_then(Value::as_str) == Some("invalid_grant") => {
            SyncError::EntrarDeNovo(detalhe)
        }
        401 => SyncError::EntrarDeNovo(detalhe),
        403 => SyncError::SemPermissao(detalhe),
        status => SyncError::Http { status, detalhe },
    }
}

fn read(req: RequestBuilder) -> Result<Reply> {
    let resp = req.send().map_err(|e| SyncError::Rede(e.to_string()))?;
    let status = resp.status().as_u16();
    let text = resp.text().unwrap_or_default();
    Ok(Reply { status, text })
}

/// POST `application/x-www-form-urlencoded`.
pub fn form(url: &str, fields: &[(&str, &str)]) -> Result<Reply> {
    read(client(url)?.post(url).form(fields))
}

pub fn get(url: &str, token: &str) -> Result<Reply> {
    read(client(url)?.get(url).bearer_auth(token))
}

/// POST (`patch = false`) ou PATCH de um corpo com seu tipo.
pub fn send(url: &str, token: &str, content_type: &str, body: &str, patch: bool) -> Result<Reply> {
    let c = client(url)?;
    let req = if patch { c.patch(url) } else { c.post(url) };
    read(
        req.bearer_auth(token)
            .header(reqwest::header::CONTENT_TYPE, content_type)
            .body(body.to_owned()),
    )
}

pub fn delete(url: &str, token: &str) -> Result<Reply> {
    read(client(url)?.delete(url).bearer_auth(token))
}

/// Codifica um valor de query com `%XX`.
pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Decodifica um valor de query com `%XX` e `+`.
pub fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len()
                && bytes[i + 1].is_ascii_hexdigit()
                && bytes[i + 2].is_ascii_hexdigit() =>
            {
                let hex = |b: u8| (b as char).to_digit(16).unwrap_or(0) as u8;
                out.push(hex(bytes[i + 1]) * 16 + hex(bytes[i + 2]));
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
