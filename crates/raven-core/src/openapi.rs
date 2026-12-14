//! OpenAPI 3 e Swagger 2: importar (cada operação vira uma requisição, com
//! corpo e respostas de exemplo tirados do schema) e exportar uma pasta.

use indexmap::IndexMap;
use serde_json::{Map, Value, json};

use crate::import::{Folder, Imported, s, text_of};
use crate::{ApiKeyIn, Auth, Body, Error, Example, Part, Request};

const METHODS: &[&str] = &["get", "post", "put", "patch", "delete", "head", "options"];

/// Segue `$ref` locais (`#/components/schemas/X`, `#/definitions/X`...).
fn deref<'a>(root: &'a Value, v: &'a Value) -> &'a Value {
    let mut cur = v;
    for _ in 0..16 {
        match cur.get("$ref").and_then(Value::as_str) {
            Some(r) if r.starts_with("#/") => {
                let ptr = r[1..].replace("~1", "/").replace("~0", "~");
                match root.pointer(&ptr) {
                    Some(t) => cur = t,
                    None => return cur,
                }
            }
            _ => return cur,
        }
    }
    cur
}

/// Um valor de exemplo para o schema (usa `example`/`default` quando há).
pub(crate) fn sample(root: &Value, schema: &Value, depth: usize) -> Value {
    let sc = deref(root, schema);
    if let Some(e) = sc.get("example") {
        return e.clone();
    }
    if let Some(e) = sc
        .get("examples")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
    {
        return e.clone();
    }
    if let Some(d) = sc.get("default") {
        return d.clone();
    }
    if let Some(e) = sc
        .get("enum")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
    {
        return e.clone();
    }
    if depth > 6 {
        return Value::Null;
    }
    if let Some(all) = sc.get("allOf").and_then(Value::as_array) {
        let mut out = Map::new();
        for part in all {
            if let Value::Object(m) = sample(root, part, depth + 1) {
                out.extend(m);
            }
        }
        return Value::Object(out);
    }
    for k in ["oneOf", "anyOf"] {
        if let Some(first) = sc.get(k).and_then(Value::as_array).and_then(|a| a.first()) {
            return sample(root, first, depth + 1);
        }
    }
    let ty = match sc.get("type") {
        Some(Value::String(t)) => t.as_str(),
        // OpenAPI 3.1: type: [string, "null"]
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .find(|t| *t != "null")
            .unwrap_or(""),
        _ if sc.get("properties").is_some() => "object",
        _ if sc.get("items").is_some() => "array",
        _ => "",
    };
    match ty {
        "object" => {
            let mut out = Map::new();
            if let Some(props) = sc.get("properties").and_then(Value::as_object) {
                for (k, p) in props {
                    out.insert(k.clone(), sample(root, p, depth + 1));
                }
            }
            Value::Object(out)
        }
        "array" => json!([sample(
            root,
            sc.get("items").unwrap_or(&Value::Null),
            depth + 1
        )]),
        "integer" => json!(0),
        "number" => json!(0.0),
        "boolean" => json!(true),
        "string" => json!(match s(sc, "format") {
            "date-time" => "2025-01-01T12:00:00Z",
            "date" => "2025-01-01",
            "email" => "ana@exemplo.com",
            "uuid" => "3fa85f64-5717-4562-b3fc-2c963f66afa6",
            "uri" | "url" => "https://exemplo.com",
            "binary" | "byte" => "",
            _ => "texto",
        }),
        _ => Value::Null,
    }
}

/// Exemplo do conteúdo (`example`, primeiro de `examples` ou do schema).
fn media_example(root: &Value, media: &Value) -> Option<Value> {
    if let Some(e) = media.get("example") {
        return Some(e.clone());
    }
    if let Some(ex) = media.get("examples").and_then(Value::as_object)
        && let Some(first) = ex.values().next()
    {
        let first = deref(root, first);
        if let Some(v) = first.get("value") {
            return Some(v.clone());
        }
    }
    media.get("schema").map(|sc| sample(root, sc, 0))
}

fn pretty(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    }
}

/// URL base: `servers[0]` (com as variáveis no padrão) ou host + basePath.
fn base_url(v: &Value) -> String {
    if let Some(srv) = v.pointer("/servers/0") {
        let mut url = s(srv, "url").to_string();
        if let Some(vars) = srv.get("variables").and_then(Value::as_object) {
            for (k, var) in vars {
                url = url.replace(&format!("{{{k}}}"), &text_of(&var["default"]));
            }
        }
        return url.trim_end_matches('/').to_string();
    }
    let host = s(v, "host");
    if host.is_empty() {
        return String::new();
    }
    let scheme = v
        .pointer("/schemes/0")
        .and_then(Value::as_str)
        .unwrap_or("https");
    format!("{scheme}://{host}{}", s(v, "basePath"))
        .trim_end_matches('/')
        .to_string()
}

/// Auth da collection pelo primeiro esquema de segurança usado.
fn security_auth(root: &Value, scheme_name: &str, warnings: &mut Vec<String>) -> Option<Auth> {
    let schemes = root
        .pointer("/components/securitySchemes")
        .or_else(|| root.get("securityDefinitions"))?;
    let sc = deref(root, schemes.get(scheme_name)?);
    let auth = match (s(sc, "type"), s(sc, "scheme").to_ascii_lowercase().as_str()) {
        ("http", "bearer") => Auth::Bearer {
            token: "{{token}}".into(),
        },
        ("http", "basic") | ("basic", _) => Auth::Basic {
            username: "{{usuario}}".into(),
            password: "{{senha}}".into(),
        },
        ("http", "digest") => Auth::Digest {
            username: "{{usuario}}".into(),
            password: "{{senha}}".into(),
        },
        ("apiKey", _) => match s(sc, "in") {
            "header" | "query" => Auth::ApiKey {
                key: s(sc, "name").into(),
                value: "{{api_key}}".into(),
                location: if s(sc, "in") == "query" {
                    ApiKeyIn::Query
                } else {
                    ApiKeyIn::Header
                },
            },
            other => {
                warnings.push(format!("API key em {other} não é suportada"));
                return None;
            }
        },
        ("oauth2", _) => {
            let flows = &sc["flows"];
            let (grant, flow) = if let Some(f) = flows.get("clientCredentials") {
                (crate::OAuthGrant::ClientCredentials, f)
            } else if let Some(f) = flows.get("password") {
                (crate::OAuthGrant::Password, f)
            } else if let Some(f) = flows.get("authorizationCode") {
                (crate::OAuthGrant::AuthorizationCode, f)
            } else if matches!(s(sc, "flow"), "application" | "password" | "accessCode") {
                // Swagger 2
                let g = match s(sc, "flow") {
                    "password" => crate::OAuthGrant::Password,
                    "accessCode" => crate::OAuthGrant::AuthorizationCode,
                    _ => crate::OAuthGrant::ClientCredentials,
                };
                (g, sc)
            } else {
                warnings.push("OAuth 2 implicit não é suportado; a auth ficou de fora".into());
                return None;
            };
            Auth::Oauth2 {
                grant,
                token_url: s(flow, "tokenUrl").into(),
                client_id: "{{client_id}}".into(),
                client_secret: "{{client_secret}}".into(),
                scope: String::new(),
                username: String::new(),
                password: String::new(),
                auth_url: s(flow, "authorizationUrl").into(),
                redirect_uri: String::new(),
            }
        }
        (t, _) => {
            warnings.push(format!("esquema de segurança {t} não suportado"));
            return None;
        }
    };
    Some(auth)
}

pub fn parse(v: &Value) -> Result<Imported, Error> {
    let swagger2 = v.get("swagger").is_some();
    let title = v
        .pointer("/info/title")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .unwrap_or("API");
    let mut imp = Imported {
        format: "openapi",
        root: Folder::new(title),
        ..Default::default()
    };
    let api_docs = v
        .pointer("/info/description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if !api_docs.is_empty() {
        imp.root.config.docs = Some(api_docs.into());
    }
    let base = base_url(v);
    imp.root
        .config
        .variables
        .insert("base_url".into(), base.clone());
    if base.is_empty() || base.starts_with('/') {
        imp.warnings.push(
            "a especificação não diz o servidor: defina base_url (ex.: http://localhost:8080)"
                .into(),
        );
    }
    // Segurança global vira auth da pasta raiz.
    if let Some(name) = v
        .pointer("/security/0")
        .and_then(Value::as_object)
        .and_then(|m| m.keys().next())
    {
        imp.root.config.auth = security_auth(v, name, &mut imp.warnings);
        if let Some(a) = &imp.root.config.auth {
            let needs = match a {
                Auth::Bearer { .. } => "token",
                Auth::Basic { .. } | Auth::Digest { .. } => "usuario e senha",
                Auth::ApiKey { .. } => "api_key",
                _ => "client_id e client_secret",
            };
            imp.warnings
                .push(format!("defina {needs} no ambiente para a auth funcionar"));
        }
    }
    let mut seen_ids = std::collections::HashSet::new();
    for (path, item) in v["paths"].as_object().into_iter().flatten() {
        let item = deref(v, item);
        let shared: Vec<&Value> = item["parameters"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        for m in METHODS {
            let Some(op) = item.get(*m) else { continue };
            let mut req = operation(v, path, m, op, &shared, swagger2, &mut imp.warnings);
            if !seen_ids.insert(format!("{m} {path}")) {
                continue;
            }
            // Sem segurança nesta operação (security: []).
            if op
                .get("security")
                .and_then(Value::as_array)
                .is_some_and(|a| a.is_empty())
                && imp.root.config.auth.is_some()
            {
                req.auth = Some(Auth::None);
            } else if let Some(name) = op
                .pointer("/security/0")
                .and_then(Value::as_object)
                .and_then(|m| m.keys().next())
            {
                let a = security_auth(v, name, &mut imp.warnings);
                if a != imp.root.config.auth {
                    req.auth = a;
                }
            }
            let tag = op
                .pointer("/tags/0")
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty());
            match tag {
                Some(t) => {
                    let docs = v["tags"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|x| s(x, "name") == t)
                        .map(|x| s(x, "description").trim().to_string())
                        .filter(|d| !d.is_empty());
                    let f = imp.root.sub(t);
                    if f.config.docs.is_none() {
                        f.config.docs = docs;
                    }
                    f.requests.push(req)
                }
                None => imp.root.requests.push(req),
            }
        }
    }
    Ok(imp)
}

fn operation(
    root: &Value,
    path: &str,
    method: &str,
    op: &Value,
    shared: &[&Value],
    swagger2: bool,
    warnings: &mut Vec<String>,
) -> Request {
    let name = [s(op, "summary"), s(op, "operationId")]
        .into_iter()
        .find(|n| !n.trim().is_empty())
        .map(|n| n.trim().to_string())
        .unwrap_or_else(|| format!("{} {path}", method.to_uppercase()));
    // {id} vira :id (o Raven mostra um campo para cada).
    let mut url_path = String::new();
    let mut rest = path;
    while let Some(i) = rest.find('{') {
        url_path.push_str(&rest[..i]);
        match rest[i..].find('}') {
            Some(j) => {
                url_path.push(':');
                url_path.push_str(&rest[i + 1..i + j]);
                rest = &rest[i + j + 1..];
            }
            None => {
                url_path.push_str(&rest[i..]);
                rest = "";
            }
        }
    }
    url_path.push_str(rest);
    let mut req = Request {
        name,
        method: method.to_uppercase(),
        url: format!("{{{{base_url}}}}{url_path}"),
        docs: s(op, "description").trim().to_string(),
        ..Default::default()
    };

    // Parâmetros da operação valem mais que os do caminho.
    let mut params: IndexMap<(String, String), &Value> = IndexMap::new();
    for p in shared
        .iter()
        .copied()
        .chain(op["parameters"].as_array().into_iter().flatten())
    {
        let p = deref(root, p);
        params.insert((s(p, "in").into(), s(p, "name").into()), p);
    }
    let mut query = Vec::new();
    let mut form: IndexMap<String, Part> = IndexMap::new();
    let mut multipart = false;
    for ((place, pname), p) in &params {
        let example = p
            .get("example")
            .cloned()
            .or_else(|| p.get("schema").map(|sc| sample(root, sc, 0)))
            .or_else(|| p.get("default").cloned())
            .unwrap_or(Value::Null);
        let val = if example.is_null() {
            String::new()
        } else {
            text_of(&example)
        };
        match place.as_str() {
            "path" => {
                req.path_params.insert(pname.clone(), val);
            }
            "query" => {
                let required = p["required"].as_bool() == Some(true);
                if required || p.get("example").is_some() {
                    query.push(format!("{pname}={val}"));
                }
            }
            "header" => {
                if !crate::import::skip_header(pname)
                    && !matches!(
                        pname.to_ascii_lowercase().as_str(),
                        "authorization" | "content-type" | "accept"
                    )
                {
                    req.headers.insert(pname.clone(), val);
                }
            }
            // Swagger 2
            "body" => {
                let ex = p
                    .get("schema")
                    .map(|sc| sample(root, sc, 0))
                    .unwrap_or(json!({}));
                req.body = Some(Body {
                    json: Some(pretty(&ex)),
                    ..Default::default()
                });
            }
            "formData" => {
                if s(p, "type") == "file" {
                    multipart = true;
                    form.insert(
                        pname.clone(),
                        Part::File {
                            file: String::new(),
                        },
                    );
                } else {
                    form.insert(pname.clone(), Part::Text(val));
                }
            }
            _ => {}
        }
    }
    if !query.is_empty() {
        req.url = format!("{}?{}", req.url, query.join("&"));
    }
    if !form.is_empty() {
        req.body = Some(if multipart {
            Body {
                multipart: Some(form),
                ..Default::default()
            }
        } else {
            Body {
                form: Some(
                    form.into_iter()
                        .map(|(k, p)| {
                            (
                                k,
                                match p {
                                    Part::Text(t) => t,
                                    Part::File { .. } => String::new(),
                                },
                            )
                        })
                        .collect(),
                ),
                ..Default::default()
            }
        });
    }

    // OpenAPI 3: requestBody
    if let Some(rb) = op.get("requestBody").map(|rb| deref(root, rb))
        && let Some(content) = rb.get("content").and_then(Value::as_object)
        && let Some((mime, media)) = content
            .iter()
            .find(|(m, _)| m.contains("json"))
            .or_else(|| content.iter().next())
    {
        let ex = media_example(root, media).unwrap_or(Value::Null);
        req.body = if mime.contains("json") {
            Some(Body {
                json: Some(pretty(&ex)),
                ..Default::default()
            })
        } else if mime.contains("x-www-form-urlencoded") || mime.contains("multipart") {
            let schema = media.get("schema").map(|sc| deref(root, sc));
            let props = schema
                .and_then(|sc| sc.get("properties"))
                .and_then(Value::as_object);
            let mut parts: IndexMap<String, Part> = IndexMap::new();
            for (k, p) in props.into_iter().flatten() {
                let p = deref(root, p);
                if s(p, "format") == "binary" {
                    parts.insert(
                        k.clone(),
                        Part::File {
                            file: String::new(),
                        },
                    );
                } else {
                    parts.insert(k.clone(), Part::Text(text_of(&ex[k])));
                }
            }
            if mime.contains("multipart") {
                Some(Body {
                    multipart: Some(parts),
                    ..Default::default()
                })
            } else {
                Some(Body {
                    form: Some(
                        parts
                            .into_iter()
                            .filter_map(|(k, p)| match p {
                                Part::Text(t) => Some((k, t)),
                                Part::File { .. } => None,
                            })
                            .collect(),
                    ),
                    ..Default::default()
                })
            }
        } else {
            Some(Body {
                text: Some(text_of(&ex)),
                ..Default::default()
            })
        };
        if !mime.contains("json") && !mime.contains("form") {
            req.headers.insert("Content-Type".into(), mime.clone());
        }
    }

    // Respostas: a de sucesso sempre (do schema); as outras só com exemplo escrito.
    let mut got_success = false;
    for (code, res) in op["responses"].as_object().into_iter().flatten() {
        let res = deref(root, res);
        let status: u16 = code
            .parse()
            .unwrap_or(if code == "default" { 500 } else { 200 });
        let success = (200..300).contains(&status);
        let (mime, ex, written) = if swagger2 {
            let written = res.pointer("/examples/application~1json").cloned();
            let ex = written
                .clone()
                .or_else(|| res.get("schema").map(|sc| sample(root, sc, 0)));
            ("application/json".to_string(), ex, written.is_some())
        } else {
            match res.get("content").and_then(Value::as_object).and_then(|c| {
                c.iter()
                    .find(|(m, _)| m.contains("json"))
                    .or_else(|| c.iter().next())
            }) {
                Some((m, media)) => {
                    let written = media.get("example").is_some() || media.get("examples").is_some();
                    (m.clone(), media_example(root, media), written)
                }
                None => (String::new(), None, false),
            }
        };
        if !(written || (success && !got_success)) {
            continue;
        }
        got_success |= success;
        let mut headers = IndexMap::new();
        if !mime.is_empty() {
            headers.insert("Content-Type".into(), mime.clone());
        }
        let desc = s(res, "description")
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        req.examples.push(Example {
            name: if desc.is_empty() { code.clone() } else { desc },
            status,
            headers,
            body: ex.map(|e| pretty(&e)).unwrap_or_default(),
            ..Default::default()
        });
    }
    if op.get("callbacks").is_some() {
        warnings.push(format!("{}: callbacks não foram importados", req.name));
    }
    req
}

// ---------- exportar ----------

/// Parte do caminho depois do `{{base_url}}` (ou do host).
fn path_of(url: &str) -> String {
    let url = url.split(['?', '#']).next().unwrap_or(url);
    let rest = if let Some(i) = url.find("://") {
        let after = &url[i + 3..];
        after.find('/').map(|j| &after[j..]).unwrap_or("/")
    } else if url.starts_with("{{") {
        url.find("}}").map(|i| &url[i + 2..]).unwrap_or(url)
    } else {
        url
    };
    // :id e {{id}} viram {id}
    let segs: Vec<String> = rest
        .split('/')
        .map(|seg| {
            if let Some(n) = seg.strip_prefix(':') {
                format!("{{{n}}}")
            } else if seg.starts_with("{{") && seg.ends_with("}}") {
                format!("{{{}}}", seg[2..seg.len() - 2].trim())
            } else {
                seg.to_string()
            }
        })
        .collect();
    let p = segs.join("/");
    if p.is_empty() { "/".into() } else { p }
}

fn op_id(name: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if upper && !out.is_empty() {
                out.push(c.to_ascii_uppercase());
            } else {
                out.push(c.to_ascii_lowercase());
            }
            upper = false;
        } else {
            upper = true;
        }
    }
    out
}

/// Gera OpenAPI 3.0 (YAML) com as requisições `(caminho, requisição)`.
pub fn export(title: &str, server: &str, reqs: &[(String, Request)]) -> (String, Vec<String>) {
    let mut warnings = Vec::new();
    let mut paths: Map<String, Value> = Map::new();
    let mut security_schemes = Map::new();
    let mut ids = std::collections::HashSet::new();
    for (file, r) in reqs {
        let method = r.method.to_ascii_lowercase();
        if !METHODS.contains(&method.as_str()) {
            warnings.push(format!("{file}: método {} não existe em OpenAPI", r.method));
            continue;
        }
        let p = path_of(&r.url);
        let entry = paths.entry(p.clone()).or_insert_with(|| json!({}));
        if entry.get(&method).is_some() {
            warnings.push(format!(
                "{file}: {} {p} repetido; ficou o primeiro",
                r.method
            ));
            continue;
        }
        let mut id = op_id(&r.name);
        while !ids.insert(id.clone()) {
            id.push('2');
        }
        let mut op = json!({ "summary": r.name, "operationId": id });
        if !r.docs.trim().is_empty() {
            op["description"] = json!(r.docs.trim());
        }
        if let Some(tag) = file
            .rsplit_once('/')
            .map(|(d, _)| d.split('/').next().unwrap_or(d))
        {
            op["tags"] = json!([tag]);
        }
        let mut params = Vec::new();
        for seg in p.split('/') {
            if let Some(n) = seg.strip_prefix('{').and_then(|x| x.strip_suffix('}')) {
                let mut prm = json!({ "name": n, "in": "path", "required": true, "schema": { "type": "string" } });
                if let Some(v) = r
                    .path_params
                    .get(n)
                    .filter(|v| !v.is_empty() && !v.contains("{{"))
                {
                    prm["example"] = json!(v);
                }
                params.push(prm);
            }
        }
        if let Some((_, q)) = r.url.split_once('?') {
            for pair in q.split('&').filter(|x| !x.is_empty()) {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                let mut prm = json!({ "name": k, "in": "query", "schema": { "type": "string" } });
                if !v.is_empty() && !v.contains("{{") {
                    prm["example"] = json!(v);
                }
                params.push(prm);
            }
        }
        for (k, v) in &r.headers {
            if matches!(
                k.to_ascii_lowercase().as_str(),
                "content-type" | "accept" | "authorization"
            ) {
                continue;
            }
            let mut prm = json!({ "name": k, "in": "header", "schema": { "type": "string" } });
            if !v.contains("{{") {
                prm["example"] = json!(v);
            }
            params.push(prm);
        }
        if !params.is_empty() {
            op["parameters"] = Value::Array(params);
        }
        if let Some(b) = &r.body {
            let content = if let Some(j) = &b.json {
                let ex = serde_json::from_str::<Value>(j).unwrap_or_else(|_| json!(j));
                json!({ "application/json": { "example": ex } })
            } else if let Some(g) = &b.graphql {
                json!({ "application/json": { "example": { "query": g.query } } })
            } else if let Some(f) = &b.form {
                let props: Map<String, Value> = f
                    .iter()
                    .map(|(k, v)| (k.clone(), json!({ "type": "string", "example": v })))
                    .collect();
                json!({ "application/x-www-form-urlencoded": { "schema": { "type": "object", "properties": props } } })
            } else if let Some(m) = &b.multipart {
                let props: Map<String, Value> = m
                    .iter()
                    .map(|(k, p)| {
                        (
                            k.clone(),
                            match p {
                                Part::File { .. } => {
                                    json!({ "type": "string", "format": "binary" })
                                }
                                Part::Text(t) => json!({ "type": "string", "example": t }),
                            },
                        )
                    })
                    .collect();
                json!({ "multipart/form-data": { "schema": { "type": "object", "properties": props } } })
            } else if let Some(t) = &b.text {
                json!({ "text/plain": { "example": t } })
            } else {
                Value::Null
            };
            if !content.is_null() {
                op["requestBody"] = json!({ "content": content });
            }
        }
        let mut responses = Map::new();
        for ex in &r.examples {
            let code = ex.status.to_string();
            if responses.contains_key(&code) {
                continue;
            }
            let ctype = ex
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
                .map(|(_, v)| v.split(';').next().unwrap_or(v).trim().to_string())
                .unwrap_or_else(|| "application/json".into());
            let body = if ctype.contains("json") {
                serde_json::from_str::<Value>(&ex.body).unwrap_or_else(|_| json!(ex.body))
            } else {
                json!(ex.body)
            };
            responses.insert(
                code,
                json!({ "description": ex.name, "content": { ctype: { "example": body } } }),
            );
        }
        if responses.is_empty() {
            responses.insert("200".into(), json!({ "description": "OK" }));
        }
        op["responses"] = Value::Object(responses);
        match &r.auth {
            Some(Auth::Bearer { .. }) => {
                security_schemes.insert(
                    "bearer".into(),
                    json!({ "type": "http", "scheme": "bearer" }),
                );
                op["security"] = json!([{ "bearer": [] }]);
            }
            Some(Auth::Basic { .. }) => {
                security_schemes
                    .insert("basic".into(), json!({ "type": "http", "scheme": "basic" }));
                op["security"] = json!([{ "basic": [] }]);
            }
            Some(Auth::Digest { .. }) => {
                security_schemes.insert(
                    "digest".into(),
                    json!({ "type": "http", "scheme": "digest" }),
                );
                op["security"] = json!([{ "digest": [] }]);
            }
            Some(Auth::ApiKey { key, location, .. }) => {
                let place = if *location == ApiKeyIn::Query {
                    "query"
                } else {
                    "header"
                };
                security_schemes.insert(
                    "apiKey".into(),
                    json!({ "type": "apiKey", "name": key, "in": place }),
                );
                op["security"] = json!([{ "apiKey": [] }]);
            }
            Some(Auth::Oauth2 {
                grant,
                token_url,
                auth_url,
                ..
            }) => {
                let flows = match grant {
                    crate::OAuthGrant::ClientCredentials => {
                        json!({ "clientCredentials": { "tokenUrl": token_url, "scopes": {} } })
                    }
                    crate::OAuthGrant::Password => {
                        json!({ "password": { "tokenUrl": token_url, "scopes": {} } })
                    }
                    crate::OAuthGrant::AuthorizationCode => json!({ "authorizationCode": {
                        "authorizationUrl": auth_url, "tokenUrl": token_url, "scopes": {}
                    } }),
                };
                security_schemes
                    .insert("oauth2".into(), json!({ "type": "oauth2", "flows": flows }));
                op["security"] = json!([{ "oauth2": [] }]);
            }
            _ => {}
        }
        entry[&method] = op;
    }
    let mut doc = json!({
        "openapi": "3.0.3",
        "info": { "title": title, "version": "1.0.0", "description": "Gerado pelo Raven." },
        "paths": paths,
    });
    if !server.is_empty() && !server.contains("{{") {
        doc["servers"] = json!([{ "url": server }]);
    } else {
        warnings
            .push("sem base_url resolvida no ambiente ativo: o OpenAPI saiu sem servers".into());
    }
    if !security_schemes.is_empty() {
        doc["components"] = json!({ "securitySchemes": security_schemes });
    }
    (serde_yaml_ng::to_string(&doc).unwrap_or_default(), warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PETS: &str = r##"
openapi: 3.0.3
info: { title: Pet Store, description: "API dos **pets**." }
tags: [{ name: pets, description: Cães e gatos }]
servers:
  - url: "https://{amb}.pets.com/v1"
    variables: { amb: { default: api } }
security: [{ token: [] }]
paths:
  /pets/{petId}:
    parameters:
      - { name: petId, in: path, required: true, schema: { type: integer, example: 7 } }
    get:
      tags: [pets]
      summary: Buscar pet
      description: Um pet pelo id.
      parameters:
        - { name: detalhes, in: query, required: true, schema: { type: boolean } }
        - { name: X-Trace, in: header, schema: { type: string, example: abc } }
      responses:
        "200":
          description: O pet
          content:
            application/json:
              schema: { $ref: "#/components/schemas/Pet" }
        "404":
          description: Não achou
          content:
            application/json:
              example: { erro: sumiu }
        "500":
          description: Erro sem exemplo
  /pets:
    post:
      tags: [pets]
      operationId: criarPet
      security: []
      requestBody:
        content:
          application/json:
            schema:
              allOf:
                - $ref: "#/components/schemas/Pet"
                - { type: object, properties: { dono: { type: string, format: email } } }
      responses: { "201": { description: Criado } }
components:
  securitySchemes:
    token: { type: http, scheme: bearer }
  schemas:
    Pet:
      type: object
      properties:
        id: { type: integer }
        nome: { type: string, example: Rex }
        tipo: { type: string, enum: [cao, gato] }
        tags: { type: array, items: { type: string } }
"##;

    #[test]
    fn importa_openapi3() {
        let v: Value = serde_yaml_ng::from_str(PETS).unwrap();
        let imp = parse(&v).unwrap();
        assert_eq!(imp.root.name, "Pet Store");
        assert_eq!(imp.root.config.docs.as_deref(), Some("API dos **pets**."));
        let pets = imp.root.folders.iter().find(|f| f.name == "pets").unwrap();
        assert_eq!(pets.config.docs.as_deref(), Some("Cães e gatos"));
        assert!(pets.requests.iter().any(|r| r.docs == "Um pet pelo id."));
        assert_eq!(
            imp.root.config.variables["base_url"],
            "https://api.pets.com/v1"
        );
        assert_eq!(
            imp.root.config.auth,
            Some(Auth::Bearer {
                token: "{{token}}".into()
            })
        );
        let pets = &imp.root.folders[0];
        assert_eq!(pets.name, "pets");
        let get = &pets.requests[0];
        assert_eq!(get.url, "{{base_url}}/pets/:petId?detalhes=true");
        assert_eq!(get.path_params["petId"], "7");
        assert_eq!(get.headers["X-Trace"], "abc");
        assert_eq!(get.examples.len(), 2, "200 do schema e 404 escrito");
        let pet: Value = serde_json::from_str(&get.examples[0].body).unwrap();
        assert_eq!(
            pet,
            json!({"id": 0, "nome": "Rex", "tipo": "cao", "tags": ["texto"]})
        );
        let post = &pets.requests[1];
        assert_eq!(post.name, "criarPet");
        assert_eq!(post.auth, Some(Auth::None));
        let body: Value =
            serde_json::from_str(post.body.as_ref().unwrap().json.as_ref().unwrap()).unwrap();
        assert_eq!(body["dono"], "ana@exemplo.com");
        assert_eq!(body["nome"], "Rex");
    }

    #[test]
    fn importa_swagger2() {
        let v = json!({
            "swagger": "2.0", "info": {"title": "Velha"}, "host": "x.com", "basePath": "/api", "schemes": ["http"],
            "paths": {"/up": {"post": {"consumes": ["multipart/form-data"], "parameters": [
                {"name": "arquivo", "in": "formData", "type": "file"},
                {"name": "nome", "in": "formData", "type": "string", "default": "a"}
            ], "responses": {"200": {"description": "ok", "schema": {"type": "object", "properties": {"ok": {"type": "boolean"}}}}}}}}
        });
        let imp = parse(&v).unwrap();
        assert_eq!(imp.root.config.variables["base_url"], "http://x.com/api");
        let r = &imp.root.requests[0];
        let m = r.body.as_ref().unwrap().multipart.as_ref().unwrap();
        assert_eq!(m["nome"], Part::Text("a".into()));
        assert!(matches!(m["arquivo"], Part::File { .. }));
        assert_eq!(r.examples[0].body, "{\n  \"ok\": true\n}");
    }

    #[test]
    fn exporta_e_reimporta() {
        let v: Value = serde_yaml_ng::from_str(PETS).unwrap();
        let imp = parse(&v).unwrap();
        let reqs: Vec<(String, Request)> = imp.root.folders[0]
            .requests
            .iter()
            .map(|r| (format!("pets/{}.yaml", r.name), r.clone()))
            .collect();
        let (yaml, warnings) = export("Pet Store", "https://api.pets.com/v1", &reqs);
        assert!(warnings.is_empty(), "{warnings:?}");
        let back: Value = serde_yaml_ng::from_str(&yaml).unwrap();
        assert_eq!(back["servers"][0]["url"], "https://api.pets.com/v1");
        let get = &back["paths"]["/pets/{petId}"]["get"];
        assert_eq!(get["operationId"], "buscarPet");
        assert_eq!(get["parameters"][0]["example"], "7");
        assert_eq!(
            get["responses"]["404"]["content"]["application/json"]["example"]["erro"],
            "sumiu"
        );
        assert!(
            back["paths"]["/pets"]["post"]["requestBody"]["content"]["application/json"]["example"]
                .is_object()
        );
        // E volta.
        let again = parse(&back).unwrap();
        assert_eq!(again.root.folders[0].requests.len(), 2);
    }
}
