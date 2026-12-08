//! Mock server: responde com os exemplos salvos nas requisições (fase 6).
//!
//! A rota vem da URL da requisição, sem esquema e host: `{{base_url}}/users/:id`
//! vira `/users/*`. Segmentos `:id`, `{id}` e `{{id}}` aceitam qualquer valor.
//! O header `X-Raven-Example: <nome>` escolhe um exemplo específico. Sem ele,
//! vale o primeiro exemplo cujas regras (`when`) batem, senão o primeiro sem
//! regras. Corpo e headers aceitam `{{request.params.id}}`, `{{request.query.x}}`,
//! `{{request.headers.x}}`, `{{request.body.campo}}` e as variáveis `{{$uuid}}` etc.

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

/// Segmentos do caminho de uma URL, sem esquema, host e query.
fn segments(url: &str) -> Vec<&str> {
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
    rest.split('/').filter(|s| !s.is_empty()).collect()
}

/// Nome do segmento dinâmico (`:id`, `{id}`, `{{id}}` → `id`).
fn param_name(seg: &str) -> Option<&str> {
    if let Some(n) = seg.strip_prefix(':') {
        return Some(n);
    }
    if let Some(n) = seg.strip_prefix("{{").and_then(|n| n.strip_suffix("}}")) {
        return Some(n.trim());
    }
    if let Some(n) = seg.strip_prefix('{').and_then(|n| n.strip_suffix('}')) {
        return Some(n);
    }
    seg.contains("{{").then_some("")
}

/// Rota de uma URL: `https://x.com/a/{{id}}?q=1` → `["a", "*"]`.
pub fn route_of(url: &str) -> Vec<String> {
    segments(url)
        .into_iter()
        .map(|s| {
            if param_name(s).is_some() {
                "*".into()
            } else {
                s.to_string()
            }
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

/// O que chegou no mock (para regras e templates).
#[derive(Debug, Clone, Default)]
pub struct Incoming {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Incoming {
    fn query(&self, k: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.as_str())
    }
    fn header(&self, k: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.as_str())
    }
}

/// `*` aceita qualquer valor presente.
fn same(want: &str, got: Option<&str>) -> bool {
    match got {
        Some(g) => want == "*" || want == g,
        None => false,
    }
}

fn rule_matches(
    w: &crate::ExampleWhen,
    req: &Incoming,
    params: &indexmap::IndexMap<String, String>,
) -> bool {
    w.params
        .iter()
        .all(|(k, v)| same(v, params.get(k).map(String::as_str)))
        && w.query.iter().all(|(k, v)| same(v, req.query(k)))
        && w.headers.iter().all(|(k, v)| same(v, req.header(k)))
        && (w.body.is_empty() || req.body.contains(&w.body))
}

/// Exemplo escolhido: pelo nome, pela primeira regra que bate ou o primeiro sem regra.
fn pick<'a>(
    examples: &'a [Example],
    wanted: Option<&str>,
    req: &Incoming,
    params: &indexmap::IndexMap<String, String>,
) -> Option<&'a Example> {
    if let Some(name) = wanted {
        return examples.iter().find(|e| e.name == name);
    }
    let ruled = |e: &&Example| e.when.as_ref().is_some_and(|w| !w.is_empty());
    examples
        .iter()
        .filter(ruled)
        .find(|e| rule_matches(e.when.as_ref().unwrap(), req, params))
        .or_else(|| examples.iter().find(|e| !ruled(e)))
}

pub struct Found {
    pub path: String,
    pub example: Example,
    /// Valores dos `:parametros` do caminho.
    pub params: indexmap::IndexMap<String, String>,
}

/// Acha o exemplo para a requisição. Rota fixa ganha de rota com `*`.
pub fn find(ws: &Workspace, req: &Incoming, wanted: Option<&str>) -> Result<Option<Found>, Error> {
    let segs: Vec<&str> = req.path.split('/').filter(|s| !s.is_empty()).collect();
    let mut best: Option<(usize, Found)> = None;
    for rel in ws.requests_in("")? {
        let Ok(r) = ws.read_request(&rel) else {
            continue;
        };
        if r.examples.is_empty() || !r.method.eq_ignore_ascii_case(&req.method) {
            continue;
        }
        let pattern = route_of(&r.url);
        if !matches(&pattern, &segs) {
            continue;
        }
        let mut params = indexmap::IndexMap::new();
        for (seg, got) in segments(&r.url).iter().zip(&segs) {
            if let Some(n) = param_name(seg).filter(|n| !n.is_empty()) {
                params.insert(n.to_string(), percent_decode(got));
            }
        }
        let Some(example) = pick(&r.examples, wanted, req, &params) else {
            continue;
        };
        let wild = pattern.iter().filter(|p| *p == "*").count();
        if best.as_ref().is_none_or(|(w, _)| wild < *w) {
            best = Some((
                wild,
                Found {
                    path: rel,
                    example: example.clone(),
                    params,
                },
            ));
        }
    }
    Ok(best.map(|(_, f)| f))
}

fn percent_decode(s: &str) -> String {
    url::form_urlencoded::parse(format!("x={s}").as_bytes())
        .next()
        .map(|(_, v)| v.into_owned())
        .unwrap_or_else(|| s.to_string())
}

/// Troca `{{request.*}}` e as variáveis dinâmicas (`{{$uuid}}`...) no texto.
pub fn render(text: &str, req: &Incoming, params: &indexmap::IndexMap<String, String>) -> String {
    if !text.contains("{{") {
        return text.to_string();
    }
    let mut vars = std::collections::HashMap::new();
    crate::vars::add_dynamic(&mut vars, text);
    let json: Option<serde_json::Value> = serde_json::from_str(&req.body).ok();
    let mut rest = text;
    while let Some(i) = rest.find("{{request.") {
        let after = &rest[i + 2..];
        let Some(end) = after.find("}}") else { break };
        let key = after[..end].trim();
        let path = &key["request.".len()..];
        let value = match path.split_once('.') {
            None if path == "method" => Some(req.method.clone()),
            None if path == "path" => Some(req.path.clone()),
            None if path == "body" => Some(req.body.clone()),
            Some(("params", k)) => params.get(k).cloned(),
            Some(("query", k)) => req.query(k).map(String::from),
            Some(("headers", k)) => req.header(k).map(String::from),
            Some(("body", k)) => json.as_ref().and_then(|j| {
                let ptr = format!("/{}", k.replace('.', "/"));
                j.pointer(&ptr).map(|v| match v {
                    serde_json::Value::String(s) => s.clone(),
                    other => other.to_string(),
                })
            }),
            _ => None,
        };
        // Sem valor vira vazio (não deixa {{...}} cru na resposta).
        vars.insert(key.to_string(), value.unwrap_or_default());
        rest = &after[end + 2..];
    }
    crate::resolve_vars(text, &vars)
}

pub(crate) async fn handle(
    State(session): State<Arc<Session>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> axum::response::Response {
    let wanted = headers
        .get("x-raven-example")
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let req = Incoming {
        method: method.to_string(),
        path: uri.path().to_string(),
        query: uri
            .query()
            .map(|q| {
                url::form_urlencoded::parse(q.as_bytes())
                    .map(|(k, v)| (k.into_owned(), v.into_owned()))
                    .collect()
            })
            .unwrap_or_default(),
        headers: headers
            .iter()
            .filter_map(|(k, v)| Some((k.to_string(), v.to_str().ok()?.to_string())))
            .collect(),
        body: String::from_utf8_lossy(&body).into_owned(),
    };
    let found = session
        .workspace()
        .and_then(|ws| find(&ws, &req, wanted.as_deref()));
    let (status, matched, example_name, response) = match found {
        Ok(Some(Found {
            path: rel,
            example: ex,
            params,
        })) => {
            if let Some(ms) = ex.delay_ms.filter(|ms| *ms > 0) {
                tokio::time::sleep(std::time::Duration::from_millis(ms.min(60_000))).await;
            }
            let status = StatusCode::from_u16(ex.status).unwrap_or(StatusCode::OK);
            let mut b = axum::response::Response::builder().status(status);
            let mut has_type = false;
            for (k, v) in &ex.headers {
                let v = render(v, &req, &params);
                if let (Ok(k), Ok(v)) = (
                    HeaderName::try_from(k.as_str()),
                    HeaderValue::try_from(v.as_str()),
                ) {
                    has_type |= k == axum::http::header::CONTENT_TYPE;
                    b = b.header(k, v);
                }
            }
            let out = render(&ex.body, &req, &params);
            if !has_type {
                let t = if serde_json::from_str::<serde_json::Value>(&out).is_ok() {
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
                b.body(Body::from(out)).unwrap(),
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

    fn ex(name: &str, status: u16, when: Option<crate::ExampleWhen>) -> Example {
        Example {
            name: name.into(),
            status,
            body: format!("{{\"ex\":\"{name}\",\"id\":\"{{{{request.params.id}}}}\"}}"),
            when,
            ..Default::default()
        }
    }

    #[test]
    fn regras_escolhem_o_exemplo_e_template_preenche() {
        let dir = crate::testutil::tempdir("mock");
        let ws = Workspace::init(&dir, "M").unwrap();
        let mut nao = crate::ExampleWhen::default();
        nao.params.insert("id".into(), "0".into());
        let mut vip = crate::ExampleWhen::default();
        vip.headers.insert("x-plano".into(), "gold".into());
        vip.query.insert("detalhes".into(), "*".into());
        let r = crate::Request {
            name: "Produto".into(),
            url: "{{base_url}}/produtos/:id".into(),
            examples: vec![
                ex("ok", 200, None),
                ex("nao", 404, Some(nao)),
                ex("vip", 200, Some(vip)),
            ],
            ..Default::default()
        };
        ws.create_request("", &r).unwrap();
        let get = |path: &str, q: &[(&str, &str)], h: &[(&str, &str)]| Incoming {
            method: "GET".into(),
            path: path.into(),
            query: q
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
            headers: h
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
            body: String::new(),
        };
        let name = |req: &Incoming| find(&ws, req, None).unwrap().map(|f| f.example.name);
        assert_eq!(name(&get("/produtos/7", &[], &[])).as_deref(), Some("ok"));
        assert_eq!(name(&get("/produtos/0", &[], &[])).as_deref(), Some("nao"));
        // Header sem diferença de maiúsculas; query "*" só precisa existir.
        assert_eq!(
            name(&get(
                "/produtos/7",
                &[("detalhes", "1")],
                &[("X-Plano", "gold")]
            ))
            .as_deref(),
            Some("vip")
        );
        assert_eq!(
            name(&get("/produtos/7", &[], &[("X-Plano", "gold")])).as_deref(),
            Some("ok")
        );
        // X-Raven-Example ganha das regras.
        let f = find(&ws, &get("/produtos/0", &[], &[]), Some("ok"))
            .unwrap()
            .unwrap();
        assert_eq!(f.example.name, "ok");
        assert_eq!(f.params["id"], "0");
        assert_eq!(
            render(&f.example.body, &get("/produtos/0", &[], &[]), &f.params),
            r#"{"ex":"ok","id":"0"}"#
        );
    }

    #[test]
    fn template_da_requisicao() {
        let req = Incoming {
            method: "POST".into(),
            path: "/pedidos".into(),
            query: vec![("loja".into(), "9".into())],
            headers: vec![("X-Cliente".into(), "ana".into())],
            body: r#"{"item":{"nome":"café","qtd":2},"tags":["a","b"]}"#.into(),
        };
        let p = indexmap::IndexMap::new();
        let out = render(
            "{{request.method}} {{request.query.loja}} {{request.headers.x-cliente}} {{request.body.item.nome}} {{request.body.item.qtd}} {{request.body.tags.1}} [{{request.body.nada}}] {{$uuid}}",
            &req,
            &p,
        );
        let (head, uuid) = out.rsplit_once(' ').unwrap();
        assert_eq!(head, "POST 9 ana café 2 b []");
        assert_eq!(uuid.len(), 36);
        assert_eq!(render("sem template", &req, &p), "sem template");
    }
}
