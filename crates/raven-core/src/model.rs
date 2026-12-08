//! Formato dos arquivos (ver PROPOSTA.md, seção 6).

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_method")]
    pub method: String,
    #[serde(default)]
    pub url: String,
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub headers: IndexMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Body>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scripts: Option<Scripts>,
    /// Autenticação. Ausente: herda da pasta (e a pasta, da de cima).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<Auth>,
    /// Timeout, redirecionamentos e TLS só desta requisição.
    #[serde(default, skip_serializing_if = "RequestOptions::is_default")]
    pub options: RequestOptions,
    /// Respostas salvas. O mock server responde com elas.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub examples: Vec<Example>,
}

/// Ajustes de rede de uma requisição. Ausente = o padrão do workspace.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RequestOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    /// Padrão: segue (até 10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_redirects: Option<bool>,
    /// Padrão: verifica (ou o que o workspace disser).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_tls: Option<bool>,
}

impl RequestOptions {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Autenticação da requisição ou da pasta. Os campos aceitam `{{variáveis}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Auth {
    /// Usa a da pasta (é o mesmo que não ter `auth`).
    Inherit,
    /// Sem autenticação, mesmo que a pasta tenha.
    None,
    Bearer {
        token: String,
    },
    Basic {
        #[serde(default)]
        username: String,
        #[serde(default)]
        password: String,
    },
    ApiKey {
        key: String,
        value: String,
        /// `header` (padrão) ou `query`.
        #[serde(default, rename = "in", skip_serializing_if = "ApiKeyIn::is_header")]
        location: ApiKeyIn,
    },
    /// OAuth 2. O token é pedido sozinho e guardado até expirar.
    Oauth2 {
        #[serde(default)]
        grant: OAuthGrant,
        token_url: String,
        client_id: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        client_secret: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        scope: String,
        /// Só no grant `password`.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        username: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        password: String,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApiKeyIn {
    #[default]
    Header,
    Query,
}

impl ApiKeyIn {
    fn is_header(&self) -> bool {
        *self == Self::Header
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OAuthGrant {
    #[default]
    ClientCredentials,
    Password,
}

/// Corpo da requisição. Só um dos campos deve estar preenchido.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Body {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// `application/x-www-form-urlencoded`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<IndexMap<String, String>>,
    /// `multipart/form-data`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multipart: Option<IndexMap<String, Part>>,
}

/// Campo de multipart: texto, ou `{ file: caminho }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Part {
    Text(String),
    File { file: String },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Scripts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post: Option<String>,
}

impl Scripts {
    pub fn is_empty(&self) -> bool {
        self.pre.as_deref().is_none_or(|s| s.trim().is_empty())
            && self.post.as_deref().is_none_or(|s| s.trim().is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Example {
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_status")]
    pub status: u16,
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub headers: IndexMap<String, String>,
    #[serde(default)]
    pub body: String,
}

fn default_method() -> String {
    "GET".into()
}

fn default_status() -> u16 {
    200
}

impl Default for Request {
    fn default() -> Self {
        Self {
            name: String::new(),
            method: default_method(),
            url: String::new(),
            headers: IndexMap::new(),
            body: None,
            scripts: None,
            auth: None,
            options: RequestOptions::default(),
            examples: Vec::new(),
        }
    }
}
