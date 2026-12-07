//! Importa collections (v2.0/v2.1) e ambientes exportados do Postman (fase 4).
//!
//! O que não tem equivalente vira aviso no relatório, com o caminho do item.

use indexmap::IndexMap;
use serde::Serialize;
use serde_json::Value;

use crate::workspace::{EnvVar, Environment, FolderConfig, Workspace};
use crate::{Body, Error, Example, Part, Request, Scripts};

#[derive(Debug, Clone, Serialize)]
pub struct ImportReport {
    pub kind: &'static str,
    pub name: String,
    /// Pasta criada (collection) ou nome do ambiente.
    pub target: String,
    pub requests: usize,
    pub folders: usize,
    pub variables: usize,
    pub warnings: Vec<String>,
}

/// APIs do Postman que o Raven não tem. Script que usa vira aviso.
const UNSUPPORTED: &[(&str, &str)] = &[
    (
        "pm.sendRequest",
        "pm.sendRequest (requisição dentro do script)",
    ),
    ("pm.cookies", "pm.cookies"),
    ("pm.iterationData", "pm.iterationData (dados de iteração)"),
    ("pm.visualizer", "pm.visualizer"),
    ("pm.execution", "pm.execution"),
    (
        "postman.setNextRequest",
        "postman.setNextRequest (fluxo do runner)",
    ),
    ("pm.vault", "pm.vault"),
    ("CryptoJS", "CryptoJS"),
    ("require(", "require()"),
    ("xml2Json", "xml2Json"),
    ("tests[", "sintaxe antiga tests[...]"),
    ("responseBody", "sintaxe antiga responseBody"),
];

/// Lê um JSON exportado do Postman e importa no workspace (collection ou ambiente).
pub fn import(ws: &Workspace, json: &str, into: &str) -> Result<ImportReport, Error> {
    let v: Value =
        serde_json::from_str(json).map_err(|e| Error::Other(format!("JSON inválido: {e}")))?;
    if v.get("item").is_some() && v.get("info").is_some() {
        import_collection(ws, &v, into)
    } else if v.get("values").is_some() {
        import_environment(ws, &v)
    } else {
        Err(Error::Other(
            "não parece uma collection (v2.1) nem um ambiente do Postman".into(),
        ))
    }
}

fn import_collection(ws: &Workspace, v: &Value, into: &str) -> Result<ImportReport, Error> {
    let name = str_at(v, &["info", "name"])
        .unwrap_or("Collection importada")
        .to_string();
    let schema = str_at(v, &["info", "schema"]).unwrap_or("");
    let mut rep = ImportReport {
        kind: "collection",
        name: name.clone(),
        target: String::new(),
        requests: 0,
        folders: 0,
        variables: 0,
        warnings: Vec::new(),
    };
    if !schema.is_empty() && !schema.contains("v2.") {
        rep.warnings.push(format!("schema não testado: {schema}"));
    }
    let root = ws.create_folder(into, &name)?;
    rep.target = root.clone();
    let mut cfg = folder_config(v, &name, &name, &mut rep);
    if let Some(vars) = v.get("variable").and_then(Value::as_array) {
        for var in vars {
            if var.get("disabled").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            if let Some(k) = var.get("key").and_then(Value::as_str) {
                cfg.variables.insert(k.into(), value_str(var.get("value")));
                rep.variables += 1;
            }
        }
    }
    ws.write_folder_config(&root, &cfg)?;
    import_items(ws, v.get("item"), &root, &name, &mut rep)?;
    Ok(rep)
}

fn import_items(
    ws: &Workspace,
    items: Option<&Value>,
    folder: &str,
    trail: &str,
    rep: &mut ImportReport,
) -> Result<(), Error> {
    let Some(items) = items.and_then(Value::as_array) else {
        return Ok(());
    };
    for item in items {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("sem nome");
        let here = format!("{trail} / {name}");
        if item.get("item").is_some() {
            let path = ws.create_folder(folder, name)?;
            let mut cfg = folder_config(item, name, &here, rep);
            // create_folder já gravou o nome bonito; preserva.
            cfg.name = ws.folder_config(&path)?.name.or(cfg.name);
            ws.write_folder_config(&path, &cfg)?;
            rep.folders += 1;
            import_items(ws, item.get("item"), &path, &here, rep)?;
        } else if let Some(r) = item.get("request") {
            let req = convert_request(item, r, name, &here, rep);
            ws.create_request(folder, &req)?;
            rep.requests += 1;
        }
    }
    Ok(())
}

/// Auth e scripts de collection ou pasta.
fn folder_config(v: &Value, name: &str, trail: &str, rep: &mut ImportReport) -> FolderConfig {
    let mut cfg = FolderConfig {
        name: Some(name.into()),
        ..Default::default()
    };
    let mut pre_auth = None;
    if let Some(auth) = v.get("auth") {
        pre_auth = convert_auth(auth, &mut cfg.headers, None, trail, rep);
    }
    let mut scripts = convert_events(v.get("event"), trail, rep);
    prepend_pre(&mut scripts, pre_auth);
    cfg.scripts = scripts;
    cfg
}

fn convert_request(
    item: &Value,
    r: &Value,
    name: &str,
    trail: &str,
    rep: &mut ImportReport,
) -> Request {
    // Formato antigo: "request": "https://..."
    if let Some(url) = r.as_str() {
        return Request {
            name: name.into(),
            url: url.into(),
            ..Default::default()
        };
    }
    let mut req = Request {
        name: name.into(),
        method: r
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("GET")
            .to_uppercase(),
        url: convert_url(r.get("url")),
        ..Default::default()
    };
    if let Some(headers) = r.get("header").and_then(Value::as_array) {
        for h in headers {
            if h.get("disabled").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            if let Some(k) = h.get("key").and_then(Value::as_str) {
                req.headers.insert(k.into(), value_str(h.get("value")));
            }
        }
    }
    let mut url = std::mem::take(&mut req.url);
    let pre_auth = r
        .get("auth")
        .and_then(|a| convert_auth(a, &mut req.headers, Some(&mut url), trail, rep));
    req.url = url;
    req.body = convert_body(r.get("body"), &req.headers, trail, rep);
    let mut scripts = convert_events(item.get("event"), trail, rep);
    prepend_pre(&mut scripts, pre_auth);
    req.scripts = scripts;
    if let Some(responses) = item.get("response").and_then(Value::as_array) {
        for (i, res) in responses.iter().enumerate() {
            let mut headers = IndexMap::new();
            if let Some(hs) = res.get("header").and_then(Value::as_array) {
                for h in hs {
                    if let Some(k) = h.get("key").and_then(Value::as_str) {
                        // Tamanho e codificação mudam no mock; melhor deixar o servidor calcular.
                        let lower = k.to_ascii_lowercase();
                        if !matches!(
                            lower.as_str(),
                            "content-length"
                                | "transfer-encoding"
                                | "content-encoding"
                                | "connection"
                        ) {
                            headers.insert(k.into(), value_str(h.get("value")));
                        }
                    }
                }
            }
            req.examples.push(Example {
                name: res
                    .get("name")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .unwrap_or_else(|| format!("exemplo {}", i + 1)),
                status: res.get("code").and_then(Value::as_u64).unwrap_or(200) as u16,
                headers,
                body: res.get("body").and_then(Value::as_str).unwrap_or("").into(),
            });
        }
    }
    req
}

fn convert_url(u: Option<&Value>) -> String {
    let Some(u) = u else { return String::new() };
    if let Some(s) = u.as_str() {
        return s.into();
    }
    let mut raw = u
        .get("raw")
        .and_then(Value::as_str)
        .map(String::from)
        .unwrap_or_else(|| {
            // Sem raw: monta de protocol/host/path/query.
            let proto = u
                .get("protocol")
                .and_then(Value::as_str)
                .map(|p| format!("{p}://"))
                .unwrap_or_default();
            let join = |k: &str, sep: &str| {
                u.get(k)
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(sep)
                    })
                    .or_else(|| u.get(k).and_then(Value::as_str).map(String::from))
                    .unwrap_or_default()
            };
            let path = join("path", "/");
            let mut s = format!(
                "{proto}{}{}{}",
                join("host", "."),
                if path.is_empty() { "" } else { "/" },
                path
            );
            if let Some(q) = u.get("query").and_then(Value::as_array) {
                let qs: Vec<String> = q
                    .iter()
                    .filter(|p| p.get("disabled").and_then(Value::as_bool) != Some(true))
                    .filter_map(|p| {
                        Some(format!(
                            "{}={}",
                            p.get("key")?.as_str()?,
                            value_str(p.get("value"))
                        ))
                    })
                    .collect();
                if !qs.is_empty() {
                    s = format!("{s}?{}", qs.join("&"));
                }
            }
            s
        });
    // Variáveis de caminho do Postman (`:id`) viram valor ou `{{id}}`.
    if let Some(vars) = u.get("variable").and_then(Value::as_array) {
        for var in vars {
            if let Some(k) = var.get("key").and_then(Value::as_str) {
                let val = value_str(var.get("value"));
                let replacement = if val.is_empty() {
                    format!("{{{{{k}}}}}")
                } else {
                    val
                };
                raw = replace_path_var(&raw, k, &replacement);
            }
        }
    }
    raw
}

fn replace_path_var(url: &str, key: &str, value: &str) -> String {
    let (path, rest) = match url.find(['?', '#']) {
        Some(i) => url.split_at(i),
        None => (url, ""),
    };
    let needle = format!(":{key}");
    let replaced: Vec<String> = path
        .split('/')
        .map(|seg| {
            if seg == needle {
                value.to_string()
            } else {
                seg.to_string()
            }
        })
        .collect();
    format!("{}{rest}", replaced.join("/"))
}

fn convert_body(
    b: Option<&Value>,
    headers: &IndexMap<String, String>,
    trail: &str,
    rep: &mut ImportReport,
) -> Option<Body> {
    let b = b?;
    if b.get("disabled").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    match b.get("mode").and_then(Value::as_str)? {
        "raw" => {
            let raw = b
                .get("raw")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if raw.is_empty() {
                return None;
            }
            let lang = str_at(b, &["options", "raw", "language"]).unwrap_or("");
            let ctype_json = headers
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case("content-type") && v.contains("json"));
            let looks_json = serde_json::from_str::<Value>(&raw).is_ok();
            if lang == "json" || ctype_json || (lang.is_empty() && looks_json) {
                Some(Body {
                    json: Some(raw),
                    ..Default::default()
                })
            } else {
                Some(Body {
                    text: Some(raw),
                    ..Default::default()
                })
            }
        }
        "urlencoded" => {
            let mut form = IndexMap::new();
            for p in b
                .get("urlencoded")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if p.get("disabled").and_then(Value::as_bool) == Some(true) {
                    continue;
                }
                if let Some(k) = p.get("key").and_then(Value::as_str) {
                    form.insert(k.to_string(), value_str(p.get("value")));
                }
            }
            Some(Body {
                form: Some(form),
                ..Default::default()
            })
        }
        "formdata" => {
            let mut parts = IndexMap::new();
            for p in b
                .get("formdata")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if p.get("disabled").and_then(Value::as_bool) == Some(true) {
                    continue;
                }
                let Some(k) = p.get("key").and_then(Value::as_str) else {
                    continue;
                };
                let part = if p.get("type").and_then(Value::as_str) == Some("file") {
                    let src = match p.get("src") {
                        Some(Value::String(s)) => s.clone(),
                        Some(Value::Array(a)) => {
                            if a.len() > 1 {
                                rep.warnings.push(format!(
                                    "{trail}: campo {k} tem vários arquivos; só o primeiro entrou"
                                ));
                            }
                            a.first().and_then(Value::as_str).unwrap_or("").to_string()
                        }
                        _ => String::new(),
                    };
                    if src.is_empty() {
                        rep.warnings
                            .push(format!("{trail}: campo de arquivo {k} sem caminho"));
                    }
                    Part::File { file: src }
                } else {
                    Part::Text(value_str(p.get("value")))
                };
                parts.insert(k.to_string(), part);
            }
            Some(Body {
                multipart: Some(parts),
                ..Default::default()
            })
        }
        "graphql" => {
            let q = b.get("graphql").cloned().unwrap_or(Value::Null);
            let query = q.get("query").and_then(Value::as_str).unwrap_or("");
            let variables = q
                .get("variables")
                .and_then(Value::as_str)
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .unwrap_or(Value::Object(Default::default()));
            rep.warnings.push(format!(
                "{trail}: corpo GraphQL convertido para JSON ({{query, variables}})"
            ));
            let body = serde_json::to_string_pretty(
                &serde_json::json!({ "query": query, "variables": variables }),
            )
            .ok()?;
            Some(Body {
                json: Some(body),
                ..Default::default()
            })
        }
        "file" => {
            rep.warnings.push(format!(
                "{trail}: corpo do tipo arquivo binário não é suportado; ficou sem corpo"
            ));
            None
        }
        "none" => None,
        other => {
            rep.warnings
                .push(format!("{trail}: corpo do tipo {other} não é suportado"));
            None
        }
    }
}

/// Converte auth em header. Devolve um pré-script quando precisa calcular na hora.
fn convert_auth(
    auth: &Value,
    headers: &mut IndexMap<String, String>,
    url: Option<&mut String>,
    trail: &str,
    rep: &mut ImportReport,
) -> Option<String> {
    let kind = auth.get("type").and_then(Value::as_str)?;
    // v2.1: "bearer": [{key, value}]; v2.0: "bearer": {token: ...}
    let param = |k: &str| -> String {
        match auth.get(kind) {
            Some(Value::Array(a)) => a
                .iter()
                .find(|p| p.get("key").and_then(Value::as_str) == Some(k))
                .map(|p| value_str(p.get("value")))
                .unwrap_or_default(),
            Some(Value::Object(o)) => value_str(o.get(k)),
            _ => String::new(),
        }
    };
    match kind {
        "noauth" | "inherit" => None,
        "bearer" => {
            headers.insert("Authorization".into(), format!("Bearer {}", param("token")));
            None
        }
        "basic" => {
            let (user, pass) = (param("username"), param("password"));
            let pair = format!("{user}:{pass}");
            if pair.contains("{{") {
                let js = serde_json::to_string(&pair).unwrap();
                Some(format!(
                    "// Auth básica importada do Postman\nreq.setHeader(\"Authorization\", \"Basic \" + btoa(pm.variables.replaceIn({js})));"
                ))
            } else {
                headers.insert(
                    "Authorization".into(),
                    format!("Basic {}", base64(pair.as_bytes())),
                );
                None
            }
        }
        "apikey" => {
            let key = param("key");
            let value = param("value");
            if param("in") == "query" {
                if let Some(u) = url {
                    let sep = if u.contains('?') { '&' } else { '?' };
                    u.push_str(&format!("{sep}{key}={value}"));
                }
            } else {
                headers.insert(key, value);
            }
            None
        }
        other => {
            rep.warnings.push(format!(
                "{trail}: auth do tipo {other} não é suportada; configure o header à mão"
            ));
            None
        }
    }
}

fn convert_events(events: Option<&Value>, trail: &str, rep: &mut ImportReport) -> Option<Scripts> {
    let mut s = Scripts::default();
    for e in events.and_then(Value::as_array).into_iter().flatten() {
        if e.get("disabled").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let code = match e.get("script").and_then(|s| s.get("exec")) {
            Some(Value::Array(lines)) => lines
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n"),
            Some(Value::String(s)) => s.clone(),
            _ => continue,
        };
        if code.trim().is_empty() {
            continue;
        }
        let phase = match e.get("listen").and_then(Value::as_str) {
            Some("prerequest") => "pré-script",
            Some("test") => "pós-script",
            _ => continue,
        };
        for (needle, label) in UNSUPPORTED {
            if code.contains(needle) {
                rep.warnings.push(format!(
                    "{trail} ({phase}): usa {label}, que o Raven não suporta"
                ));
            }
        }
        if phase == "pré-script" {
            s.pre = Some(code);
        } else {
            s.post = Some(code);
        }
    }
    (!s.is_empty()).then_some(s)
}

fn prepend_pre(scripts: &mut Option<Scripts>, extra: Option<String>) {
    let Some(extra) = extra else { return };
    let s = scripts.get_or_insert_with(Scripts::default);
    s.pre = Some(match s.pre.take() {
        Some(p) => format!("{extra}\n{p}"),
        None => extra,
    });
}

fn import_environment(ws: &Workspace, v: &Value) -> Result<ImportReport, Error> {
    let name = v.get("name").and_then(Value::as_str).unwrap_or("importado");
    let file_name = crate::file::slugify(name);
    let mut rep = ImportReport {
        kind: "environment",
        name: name.into(),
        target: file_name.clone(),
        requests: 0,
        folders: 0,
        variables: 0,
        warnings: Vec::new(),
    };
    if ws.list_environments()?.contains(&file_name) {
        return Err(Error::AlreadyExists(format!("ambiente {file_name}")));
    }
    let mut env = Environment {
        name: file_name,
        variables: Vec::new(),
    };
    for val in v
        .get("values")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if val.get("enabled").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        let Some(key) = val.get("key").and_then(Value::as_str) else {
            continue;
        };
        let secret = val.get("type").and_then(Value::as_str) == Some("secret") || looks_secret(key);
        env.variables.push(EnvVar {
            key: key.into(),
            value: value_str(val.get("value")),
            secret,
        });
        rep.variables += 1;
    }
    ws.write_environment(&env)?;
    Ok(rep)
}

/// Por segurança, nomes com cara de segredo vão para o arquivo fora do git.
fn looks_secret(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    [
        "token",
        "secret",
        "password",
        "passwd",
        "senha",
        "apikey",
        "api_key",
        "client_secret",
        "private",
    ]
    .iter()
    .any(|w| k.contains(w))
}

fn str_at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut cur = v;
    for p in path {
        cur = cur.get(p)?;
    }
    cur.as_str()
}

fn value_str(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

fn base64(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::tempdir;
    use crate::workspace::Node;

    const COLLECTION: &str = include_str!("../tests/fixtures/postman_collection.json");
    const ENVIRONMENT: &str = include_str!("../tests/fixtures/postman_environment.json");

    fn ws() -> Workspace {
        Workspace::init(&tempdir("postman"), "P").unwrap()
    }

    #[test]
    fn importa_collection() {
        let w = ws();
        let rep = import(&w, COLLECTION, "").unwrap();
        assert_eq!(rep.kind, "collection");
        assert_eq!(rep.target, "loja-api");
        assert_eq!((rep.requests, rep.folders, rep.variables), (5, 1, 2));

        let root = w.folder_config("loja-api").unwrap();
        assert_eq!(root.name.as_deref(), Some("Loja API"));
        assert_eq!(root.variables["base_url"], "https://loja.exemplo.com");
        assert_eq!(root.headers["Authorization"], "Bearer {{token}}");

        let tree = w.tree().unwrap();
        let Node::Folder { children, .. } = &tree[0] else {
            panic!()
        };
        assert!(matches!(&children[0], Node::Folder { name, .. } if name == "Produtos"));

        let login = w.read_request("loja-api/login.yaml").unwrap();
        assert_eq!(login.method, "POST");
        assert!(
            login
                .body
                .as_ref()
                .unwrap()
                .json
                .as_ref()
                .unwrap()
                .contains("\"user\"")
        );
        assert!(
            login
                .scripts
                .as_ref()
                .unwrap()
                .post
                .as_ref()
                .unwrap()
                .contains("pm.environment.set")
        );

        let get = w
            .read_request("loja-api/produtos/buscar-produto.yaml")
            .unwrap();
        assert_eq!(get.url, "{{base_url}}/products/{{id}}?full=true");
        assert_eq!(get.examples.len(), 1);
        assert_eq!(get.examples[0].status, 200);
        assert!(!get.examples[0].headers.contains_key("Content-Length"));

        let form = w
            .read_request("loja-api/produtos/criar-com-foto.yaml")
            .unwrap();
        let parts = form.body.unwrap().multipart.unwrap();
        assert_eq!(parts["nome"], Part::Text("Cadeira".into()));
        assert_eq!(
            parts["foto"],
            Part::File {
                file: "/tmp/foto.png".into()
            }
        );

        let basic = w.read_request("loja-api/admin-basico.yaml").unwrap();
        assert_eq!(basic.headers["Authorization"], "Basic YWRtaW46MTIzNDU=");
        assert_eq!(basic.headers.get("X-Desligado"), None);

        let urlenc = w.read_request("loja-api/token-oauth.yaml").unwrap();
        assert_eq!(
            urlenc.body.unwrap().form.unwrap()["grant_type"],
            "client_credentials"
        );

        assert!(
            rep.warnings.iter().any(|w| w.contains("pm.sendRequest")),
            "{:?}",
            rep.warnings
        );
        assert!(
            rep.warnings.iter().any(|w| w.contains("oauth2")),
            "{:?}",
            rep.warnings
        );
    }

    #[test]
    fn importa_ambiente_com_segredos() {
        let w = ws();
        let rep = import(&w, ENVIRONMENT, "").unwrap();
        assert_eq!(
            (rep.kind, rep.target.as_str(), rep.variables),
            ("environment", "loja-producao", 3)
        );
        let env = w.read_environment("loja-producao").unwrap();
        let get = |k: &str| env.variables.iter().find(|v| v.key == k).unwrap().clone();
        assert!(!get("base_url").secret);
        assert!(get("token").secret, "nome com cara de segredo");
        assert!(get("chave").secret, "tipo secret no Postman");
        assert!(env.variables.iter().all(|v| v.key != "desligada"));
        assert!(matches!(
            import(&w, ENVIRONMENT, ""),
            Err(Error::AlreadyExists(_))
        ));
    }

    #[test]
    fn json_desconhecido() {
        assert!(import(&ws(), "{\"a\":1}", "").is_err());
        assert!(import(&ws(), "nao json", "").is_err());
    }

    #[test]
    fn base64_basico() {
        assert_eq!(base64(b"admin:12345"), "YWRtaW46MTIzNDU=");
        assert_eq!(base64(b"u:p"), "dTpw");
        assert_eq!(base64(b"ab"), "YWI=");
    }
}
