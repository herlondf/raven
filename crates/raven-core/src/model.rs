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
    /// Valores dos `:nome` do caminho (`/users/:id`). Podem ter `{{variáveis}}`.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub path_params: IndexMap<String, String>,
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
    /// Documentação em Markdown.
    #[serde(
        default,
        alias = "description",
        skip_serializing_if = "String::is_empty"
    )]
    pub docs: String,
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
    /// Headers automáticos desligados nesta requisição (nomes em minúsculas):
    /// `user-agent`, `accept-encoding`, `connection`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off_headers: Vec<String>,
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
        /// Só no grant `authorization_code`: página de login do provedor.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        auth_url: String,
        /// Para onde o provedor manda o código: `http://127.0.0.1:<porta>/<caminho>`
        /// ou `localhost`. Vazio: `http://127.0.0.1:7779/callback`.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        redirect_uri: String,
    },
    /// AWS Signature V4. A assinatura é feita no envio, sobre a requisição final.
    #[serde(rename = "awsv4")]
    AwsV4 {
        #[serde(default)]
        access_key: String,
        #[serde(default)]
        secret_key: String,
        #[serde(default)]
        region: String,
        #[serde(default)]
        service: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        session_token: String,
    },
    /// HTTP Digest (RFC 7616: MD5 e SHA-256, qop=auth). Responde ao 401 do servidor.
    Digest {
        #[serde(default)]
        username: String,
        #[serde(default)]
        password: String,
    },
    /// OAuth 1.0a com HMAC-SHA1, no header `Authorization`.
    Oauth1 {
        #[serde(default)]
        consumer_key: String,
        #[serde(default)]
        consumer_secret: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        token: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        token_secret: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        realm: String,
    },
}

impl Auth {
    /// Assinada no envio, sobre a requisição final (URL, headers e corpo prontos).
    pub fn signs_request(&self) -> bool {
        matches!(
            self,
            Auth::AwsV4 { .. } | Auth::Digest { .. } | Auth::Oauth1 { .. }
        )
    }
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
    /// Login no navegador, com PKCE (S256).
    AuthorizationCode,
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
    /// Operação GraphQL; vai como JSON `{query, variables}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphql: Option<GraphQl>,
    /// Arquivo enviado como bytes crus. Caminho relativo vale a partir do
    /// workspace; aceita `{{variáveis}}`. Content-Type pela extensão.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary: Option<String>,
}

/// Content-Type pela extensão do arquivo (`application/octet-stream` se não souber).
pub fn mime_for(path: &str) -> String {
    mime_guess::from_path(path)
        .first_raw()
        .unwrap_or("application/octet-stream")
        .to_string()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GraphQl {
    #[serde(default)]
    pub query: String,
    /// JSON das variáveis (aceita `{{variáveis}}` do Raven).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub variables: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operation_name: Option<String>,
}

impl Request {
    /// Troca o corpo GraphQL pelo JSON que vai no fio. Depois disso, scripts,
    /// variáveis e gerar código tratam como um corpo JSON qualquer.
    pub fn graphql_as_json(&mut self) {
        if let Some(b) = &mut self.body
            && let Some(g) = b.graphql.take()
        {
            b.json = Some(crate::graphql::payload(
                &g.query,
                &g.variables,
                g.operation_name.as_deref(),
            ));
            if !self
                .headers
                .keys()
                .any(|k| k.eq_ignore_ascii_case("accept"))
            {
                self.headers.insert(
                    "Accept".into(),
                    "application/graphql-response+json, application/json".into(),
                );
            }
        }
    }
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
    /// Mock: só responde com este exemplo quando a requisição bate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<ExampleWhen>,
    /// Mock: espera antes de responder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay_ms: Option<u64>,
}

impl Default for Example {
    fn default() -> Self {
        Self {
            name: String::new(),
            status: 200,
            headers: IndexMap::new(),
            body: String::new(),
            when: None,
            delay_ms: None,
        }
    }
}

/// Regras do mock: tudo que estiver preenchido precisa bater.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExampleWhen {
    /// Parâmetros do caminho (`:id` da URL).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub params: IndexMap<String, String>,
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub query: IndexMap<String, String>,
    /// Nome sem diferença de maiúsculas.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub headers: IndexMap<String, String>,
    /// O corpo contém este texto.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
}

impl ExampleWhen {
    pub fn is_empty(&self) -> bool {
        self.params.is_empty()
            && self.query.is_empty()
            && self.headers.is_empty()
            && self.body.is_empty()
    }
}

fn default_method() -> String {
    "GET".into()
}

fn default_status() -> u16 {
    200
}

/// Troca `:nome` no caminho da URL pelo valor (só segmentos inteiros, fora
/// do host e da query). Sem valor, o `:nome` fica como está.
pub fn apply_path_params(url: &str, params: &IndexMap<String, String>) -> String {
    if params.is_empty() {
        return url.to_string();
    }
    let (base, rest) = match url.find(['?', '#']) {
        Some(i) => url.split_at(i),
        None => (url, ""),
    };
    // Pula o esquema e o host (e um {{base_url}} no começo).
    let start = if let Some(i) = base.find("://") {
        base[i + 3..]
            .find('/')
            .map(|j| i + 3 + j)
            .unwrap_or(base.len())
    } else if base.starts_with("{{") {
        base.find("}}").map(|i| i + 2).unwrap_or(0)
    } else {
        0
    };
    let (head, path) = base.split_at(start);
    let path = path
        .split('/')
        .map(
            |seg| match seg.strip_prefix(':').and_then(|n| params.get(n)) {
                Some(v) if !v.is_empty() => v.clone(),
                _ => seg.to_string(),
            },
        )
        .collect::<Vec<_>>()
        .join("/");
    format!("{head}{path}{rest}")
}

impl Default for Request {
    fn default() -> Self {
        Self {
            name: String::new(),
            method: default_method(),
            url: String::new(),
            path_params: IndexMap::new(),
            headers: IndexMap::new(),
            body: None,
            scripts: None,
            auth: None,
            options: RequestOptions::default(),
            examples: Vec::new(),
            docs: String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn troca_parametros_do_caminho() {
        let p: IndexMap<String, String> = [
            ("id".into(), "7".into()),
            ("sub".into(), "{{x}}".into()),
            ("vazio".into(), "".into()),
        ]
        .into();
        assert_eq!(
            apply_path_params("{{base_url}}/users/:id/itens/:sub?q=:id", &p),
            "{{base_url}}/users/7/itens/{{x}}?q=:id"
        );
        assert_eq!(
            apply_path_params("http://h:8080/a/:id/:vazio/:outro", &p),
            "http://h:8080/a/7/:vazio/:outro"
        );
        assert_eq!(apply_path_params("/users/:idade", &p), "/users/:idade");
    }
}
