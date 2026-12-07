//! Mock server: responde com os exemplos salvos nas requisições (fase 6).
//!
//! A rota vem da URL da requisição, sem esquema e host: `{{base_url}}/users/:id`
//! vira `/users/*`. Segmentos `:id`, `{id}` e `{{id}}` aceitam qualquer valor.
//! O header `X-Raven-Example: <nome>` escolhe um exemplo específico.

use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri};
use serde::{Deserialize, Serialize};

use crate::session::{Event, Session};
use crate::workspace::Workspace;
use crate::{Error, Example};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MockConfig {
    pub port: u16,
}

#[derive(Debug, Clone, Serialize)]
pub struct MockRoute {
    pub method: String,
    pub pattern: String,
    /// Requisição de origem.
    pub path: String,
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MockStatus {
    pub running: bool,
    pub port: Option<u16>,
    pub url: Option<String>,
    pub routes: Vec<MockRoute>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MockHit {
    pub ts: i64,
    pub method: String,
    pub path: String,
    pub status: u16,
    /// Requisição cujo exemplo respondeu.
    pub matched: Option<String>,
    pub example: Option<String>,
}

/// Rota de uma URL: `https://x.com/a/{{id}}?q=1` → `["a", "*"]`.
pub fn route_of(url: &str) -> Vec<String> {
    let mut rest = url.trim();
    if let Some(i) = rest.find("://") {
        rest = &rest[i + 3..];
        rest = rest.find('/').map(|i| &rest[i..]).unwrap_or("/");
    } else if rest.starts_with("{{") {
        // {{base_url}}/users → /users
        if let Some(end) = rest.find("}}") {
            rest = &rest[end + 2..];
        }
    }
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    rest.split('/')
        .filter(|s| !s.is_empty())
        .map(|s| {
            let dynamic =
                s.starts_with(':') || (s.starts_with('{') && s.ends_with('}')) || s.contains("{{");
            if dynamic { "*".into() } else { s.to_string() }
        })
        .collect()
}

fn matches(pattern: &[String], path: &[&str]) -> bool {
    pattern.len() == path.len() && pattern.iter().zip(path).all(|(p, s)| p == "*" || p == s)
}

pub fn routes(ws: &Workspace) -> Result<Vec<MockRoute>, Error> {
    let mut out = Vec::new();
    for path in ws.requests_in("")? {
        let Ok(req) = ws.read_request(&path) else {
            continue;
        };
        if req.examples.is_empty() {
            continue;
        }
        out.push(MockRoute {
            method: req.method.to_uppercase(),
            pattern: format!("/{}", route_of(&req.url).join("/")),
            path,
            examples: req.examples.iter().map(|e| e.name.clone()).collect(),
        });
    }
    Ok(out)
}

/// Acha o exemplo para `método caminho`. Rota fixa ganha de rota com `*`.
pub fn find(
    ws: &Workspace,
    method: &str,
    path: &str,
    wanted: Option<&str>,
) -> Result<Option<(String, Example)>, Error> {
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut best: Option<(usize, String, Example)> = None;
    for rel in ws.requests_in("")? {
        let Ok(req) = ws.read_request(&rel) else {
            continue;
        };
        if req.examples.is_empty() || !req.method.eq_ignore_ascii_case(method) {
            continue;
        }
        let pattern = route_of(&req.url);
        if !matches(&pattern, &segs) {
            continue;
        }
        let wild = pattern.iter().filter(|p| *p == "*").count();
        let example = match wanted {
            Some(name) => match req.examples.iter().find(|e| e.name == name) {
                Some(e) => e.clone(),
                None => continue,
            },
            None => req.examples[0].clone(),
        };
        if best.as_ref().is_none_or(|(w, _, _)| wild < *w) {
            best = Some((wild, rel, example));
        }
    }
    Ok(best.map(|(_, rel, ex)| (rel, ex)))
}

pub(crate) async fn handle(
    State(session): State<Arc<Session>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    _body: Bytes,
) -> axum::response::Response {
    let wanted = headers
        .get("x-raven-example")
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let found = session
        .workspace()
        .and_then(|ws| find(&ws, method.as_str(), uri.path(), wanted.as_deref()));
    let (status, matched, example_name, response) = match found {
        Ok(Some((rel, ex))) => {
            let status = StatusCode::from_u16(ex.status).unwrap_or(StatusCode::OK);
            let mut b = axum::response::Response::builder().status(status);
            let mut has_type = false;
            for (k, v) in &ex.headers {
                if let (Ok(k), Ok(v)) = (
                    HeaderName::try_from(k.as_str()),
                    HeaderValue::try_from(v.as_str()),
                ) {
                    has_type |= k == axum::http::header::CONTENT_TYPE;
                    b = b.header(k, v);
                }
            }
            if !has_type {
                let t = if serde_json::from_str::<serde_json::Value>(&ex.body).is_ok() {
                    "application/json"
                } else {
                    "text/plain; charset=utf-8"
                };
                b = b.header(axum::http::header::CONTENT_TYPE, t);
            }
            (
                status.as_u16(),
                Some(rel),
                Some(ex.name.clone()),
                b.body(Body::from(ex.body)).unwrap(),
            )
        }
        Ok(None) => {
            let msg = serde_json::json!({
                "erro": format!("nenhum exemplo para {} {}", method, uri.path())
            });
            (404, None, None, json_response(StatusCode::NOT_FOUND, msg))
        }
        Err(e) => {
            let msg = serde_json::json!({ "erro": e.to_string() });
            (
                500,
                None,
                None,
                json_response(StatusCode::INTERNAL_SERVER_ERROR, msg),
            )
        }
    };
    session.emit(Event::MockHit {
        hit: MockHit {
            ts: crate::servers::now_ms(),
            method: method.to_string(),
            path: uri.to_string(),
            status,
            matched,
            example: example_name,
        },
    });
    response
}

fn json_response(status: StatusCode, v: serde_json::Value) -> axum::response::Response {
    axum::response::Response::builder()
        .status(status)
        .header(axum::http::header::CONTENT_TYPE, "application/json")
        .body(Body::from(v.to_string()))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rota_da_url() {
        assert_eq!(route_of("{{base_url}}/users/:id"), ["users", "*"]);
        assert_eq!(
            route_of("https://api.x.com/v1/users/{{id}}?q=1"),
            ["v1", "users", "*"]
        );
        assert_eq!(route_of("http://localhost:3000"), Vec::<String>::new());
        assert_eq!(route_of("/a/{id}/b"), ["a", "*", "b"]);
    }
}
