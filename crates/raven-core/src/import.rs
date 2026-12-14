//! Importar de outros clientes e formatos: descobre o formato pelo conteúdo
//! e grava pastas, requisições e ambientes no workspace.
//!
//! Formatos: Postman (collection e ambiente), OpenAPI 3 e Swagger 2 (JSON ou
//! YAML), Insomnia (v4 JSON e v5 YAML), Bruno (pasta) e HAR.

use std::path::Path;

use indexmap::IndexMap;
use serde_json::Value;

use crate::postman::ImportReport;
use crate::workspace::{EnvVar, Environment, FolderConfig, Workspace};
use crate::{ApiKeyIn, Auth, Body, Error, Example, Part, Request};

/// Pasta já convertida, pronta para gravar.
#[derive(Debug, Default)]
pub struct Folder {
    pub name: String,
    pub config: FolderConfig,
    pub folders: Vec<Folder>,
    pub requests: Vec<Request>,
}

impl Folder {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Default::default()
        }
    }

    /// Subpasta pelo nome (cria se não existe).
    pub fn sub(&mut self, name: &str) -> &mut Folder {
        let i = match self.folders.iter().position(|f| f.name == name) {
            Some(i) => i,
            None => {
                self.folders.push(Folder::new(name));
                self.folders.len() - 1
            }
        };
        &mut self.folders[i]
    }
}

#[derive(Debug, Default)]
pub struct Imported {
    /// "openapi", "insomnia", "bruno", "har"...
    pub format: &'static str,
    pub root: Folder,
    pub environments: Vec<Environment>,
    pub warnings: Vec<String>,
}

/// Importa um arquivo (ou a pasta de uma collection do Bruno) em `into`.
pub fn import_path(ws: &Workspace, path: &Path, into: &str) -> Result<ImportReport, Error> {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        return import_dump(ws, &stem(path), zip_files(path)?, into);
    }
    if path.is_dir() {
        if !path.join("bruno.json").exists() {
            let files = dir_files(path)?;
            if files.iter().any(|(_, t)| is_postman(t)) {
                return import_dump(ws, &stem(path), files, into);
            }
        }
        let imp = crate::bruno::parse_dir(path)?;
        return write(ws, into, imp);
    }
    let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
    let text = text.trim_start_matches('\u{feff}');
    let v: Option<Value> = serde_json::from_str(text)
        .ok()
        .or_else(|| serde_yaml_ng::from_str(text).ok());
    let Some(v) = v.filter(|v| v.is_object()) else {
        if text.trim_start().starts_with("meta {") {
            return Err(Error::Other(
                "isso é um arquivo do Bruno: importe a pasta da collection (a que tem bruno.json)"
                    .into(),
            ));
        }
        return Err(Error::Other(
            "não deu para ler: o arquivo não é JSON nem YAML".into(),
        ));
    };
    let imp = if v.get("openapi").is_some() || v.get("swagger").is_some() {
        crate::openapi::parse(&v)?
    } else if v.get("_type").and_then(Value::as_str) == Some("export") {
        insomnia_v4(&v)?
    } else if v
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|t| t.starts_with("collection.insomnia.rest/5"))
    {
        insomnia_v5(&v)?
    } else if v.pointer("/log/entries").is_some() {
        har(&v)?
    } else if (v.get("item").is_some() && v.get("info").is_some()) || v.get("values").is_some() {
        return crate::postman::import(ws, text, into);
    } else {
        return Err(Error::Other(
            "formato não reconhecido: aceito Postman, OpenAPI/Swagger, Insomnia, Bruno e HAR"
                .into(),
        ));
    };
    write(ws, into, imp)
}

// ----- exportação completa do Postman -----
// "Export data" da conta do Postman: um zip (ou a pasta dele) com collections/,
// environments/, workspaces.json, apis.json e packages/. Importa todas as
// collections e ambientes; o resto não tem equivalente no Raven.

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Postman".into())
}

fn is_postman(text: &str) -> bool {
    serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
        .ok()
        .is_some_and(|v| {
            (v.get("item").is_some() && v.get("info").is_some())
                || (v.get("values").is_some_and(Value::is_array)
                    && v.get("_postman_variable_scope").is_some())
        })
}

/// Os .json do zip, com o caminho dentro dele.
fn zip_files(path: &Path) -> Result<Vec<(String, String)>, Error> {
    let file = std::fs::File::open(path).map_err(|e| Error::io(path, e))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|e| Error::Other(format!("não deu para abrir o zip: {e}")))?;
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip
            .by_index(i)
            .map_err(|e| Error::Other(format!("zip corrompido: {e}")))?;
        let name = f.name().unwrap_or_default().to_string();
        if !f.is_file()
            || !name.to_ascii_lowercase().ends_with(".json")
            || name.contains("__MACOSX")
        {
            continue;
        }
        let mut text = String::new();
        if std::io::Read::read_to_string(&mut f, &mut text).is_ok() {
            out.push((name, text));
        }
    }
    Ok(out)
}

/// Os .json da pasta e das subpastas.
fn dir_files(dir: &Path) -> Result<Vec<(String, String)>, Error> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)
            .map_err(|e| Error::io(&d, e))?
            .flatten()
        {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("json"))
                && let Ok(text) = std::fs::read_to_string(&p)
            {
                let rel = p
                    .strip_prefix(dir)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .into_owned();
                out.push((rel, text));
            }
        }
    }
    Ok(out)
}

fn import_dump(
    ws: &Workspace,
    name: &str,
    mut files: Vec<(String, String)>,
    into: &str,
) -> Result<ImportReport, Error> {
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut rep = ImportReport {
        kind: "dump",
        name: name.to_string(),
        target: into.to_string(),
        requests: 0,
        folders: 0,
        variables: 0,
        warnings: Vec::new(),
        collections: 0,
        environments: 0,
    };
    // Pacotes da biblioteca do Postman (pm.require) primeiro: a importação das
    // collections avisa só dos que faltarem.
    for (path, text) in &files {
        let text = text.trim_start_matches('\u{feff}');
        if (path.contains("packages/") || path.contains("packages\\"))
            && !is_postman(text)
            && let Ok(v) = serde_json::from_str::<Value>(text)
            && let Some(n) = v.get("name").and_then(Value::as_str)
        {
            let code = v.get("script").and_then(Value::as_str).unwrap_or_default();
            let dest = crate::script::package_path(&ws.root, n);
            if let Some(dir) = dest.parent() {
                std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
            }
            std::fs::write(&dest, code).map_err(|e| Error::io(&dest, e))?;
        }
    }
    for (path, text) in &files {
        let text = text.trim_start_matches('\u{feff}');
        if !is_postman(text) {
            continue;
        }
        let r = crate::postman::import(ws, text, into)
            .map_err(|e| Error::Other(format!("{path}: {e}")))?;
        if r.kind == "environment" {
            rep.environments += 1;
        } else {
            rep.collections += 1;
            rep.requests += r.requests;
            rep.folders += r.folders;
        }
        rep.variables += r.variables;
        rep.warnings.extend(r.warnings);
    }
    if rep.collections + rep.environments == 0 {
        return Err(Error::Other(
            "não achei collection nem ambiente do Postman aí dentro".into(),
        ));
    }
    Ok(rep)
}

/// Um workspace do Raven criado a partir da exportação do Postman.
#[derive(Debug, serde::Serialize)]
pub struct ImportedWorkspace {
    pub path: std::path::PathBuf,
    pub name: String,
    pub report: ImportReport,
}

/// É a exportação completa do Postman (zip, ou a pasta dele)?
pub fn is_postman_export(path: &Path) -> bool {
    let files = if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        zip_files(path).unwrap_or_default()
    } else if path.is_dir() && !path.join("bruno.json").exists() {
        dir_files(path).unwrap_or_default()
    } else {
        return false;
    };
    files.iter().any(|(_, t)| is_postman(t))
}

/// Exportação completa do Postman → um workspace do Raven para cada workspace do
/// Postman que tem alguma coisa, dentro de `home`. O que o `workspaces.json` não
/// diz de onde é vai para o workspace com mais collections.
pub fn import_postman_export(home: &Path, path: &Path) -> Result<Vec<ImportedWorkspace>, Error> {
    let mut files = if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        zip_files(path)?
    } else {
        dir_files(path)?
    };
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let parse = |t: &str| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok();
    let index: Vec<Value> = files
        .iter()
        .find(|(p, _)| p.rsplit(['/', '\\']).next() == Some("workspaces.json"))
        .and_then(|(_, t)| parse(t))
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();

    // Cada arquivo do Postman: id da collection ou nome do ambiente.
    let postman: Vec<(usize, Option<String>, Option<String>)> = files
        .iter()
        .enumerate()
        .filter(|(_, (_, t))| is_postman(t))
        .filter_map(|(i, (_, t))| {
            let v = parse(t)?;
            let col = v
                .pointer("/info/_postman_id")
                .and_then(Value::as_str)
                .map(String::from);
            let env = v
                .get("values")
                .and_then(|_| v.get("name"))
                .and_then(Value::as_str)
                .map(String::from);
            Some((i, col, env))
        })
        .collect();
    if postman.is_empty() {
        return Err(Error::Other(
            "não achei collection nem ambiente do Postman aí dentro".into(),
        ));
    }

    let ids = |w: &Value, key: &str, field: &str| -> Vec<String> {
        w.get(key)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.get(field)?.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    let mut used = std::collections::HashSet::new();
    for w in &index {
        let name = w
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Postman")
            .to_string();
        let cols = ids(w, "collections", "id");
        let envs = ids(w, "environments", "name");
        let mine: Vec<usize> = postman
            .iter()
            .filter(|(i, c, e)| {
                !used.contains(i)
                    && (c.as_ref().is_some_and(|c| cols.contains(c))
                        || e.as_ref().is_some_and(|e| envs.contains(e)))
            })
            .map(|(i, _, _)| *i)
            .collect();
        used.extend(mine.iter().copied());
        if !mine.is_empty() {
            groups.push((name, mine));
        }
    }
    let rest: Vec<usize> = postman
        .iter()
        .map(|(i, _, _)| *i)
        .filter(|i| !used.contains(i))
        .collect();
    if !rest.is_empty() {
        let count_cols = |g: &(String, Vec<usize>)| {
            g.1.iter()
                .filter(|i| postman.iter().any(|(j, c, _)| j == *i && c.is_some()))
                .count()
        };
        match groups.iter_mut().rev().max_by_key(|g| count_cols(g)) {
            Some(g) => g.1.extend(rest),
            None => groups.push(("Postman".into(), rest)),
        }
    }
    // O mais cheio primeiro: é o que abre depois da importação. Pacotes (pm.require) vão em todos.
    groups.sort_by_key(|g| std::cmp::Reverse(g.1.len()));
    let packages: Vec<usize> = (0..files.len())
        .filter(|i| files[*i].0.contains("packages/") && !postman.iter().any(|(j, _, _)| j == i))
        .collect();

    std::fs::create_dir_all(home).map_err(|e| Error::io(home, e))?;
    let mut out = Vec::new();
    for (name, idx) in groups {
        let ws = crate::home::create(home, &name)?;
        let mut mine: Vec<(String, String)> = idx.iter().map(|i| files[*i].clone()).collect();
        mine.extend(packages.iter().map(|i| files[*i].clone()));
        let report = import_dump(&ws, &name, mine, "")?;
        out.push(ImportedWorkspace {
            path: ws.root.clone(),
            name,
            report,
        });
    }
    Ok(out)
}

/// Grava a árvore e os ambientes.
pub fn write(ws: &Workspace, into: &str, imp: Imported) -> Result<ImportReport, Error> {
    let mut rep = ImportReport {
        kind: imp.format,
        name: imp.root.name.clone(),
        target: String::new(),
        requests: 0,
        folders: 0,
        variables: imp.root.config.variables.len(),
        warnings: imp.warnings,
        collections: 0,
        environments: 0,
    };
    rep.target = write_folder(ws, into, &imp.root, &mut rep, true)?;
    let existing = ws.list_environments()?;
    for mut env in imp.environments {
        env.name = crate::file::slugify(&env.name);
        if env.name.is_empty() {
            env.name = "importado".into();
        }
        if existing.contains(&env.name) {
            rep.warnings.push(format!(
                "ambiente {} já existe; ficou como estava",
                env.name
            ));
            continue;
        }
        rep.variables += env.variables.len();
        ws.write_environment(&env)?;
    }
    Ok(rep)
}

fn write_folder(
    ws: &Workspace,
    parent: &str,
    f: &Folder,
    rep: &mut ImportReport,
    root: bool,
) -> Result<String, Error> {
    let path = ws.create_folder(parent, &f.name)?;
    let mut cfg = f.config.clone();
    cfg.name = Some(f.name.clone());
    ws.write_folder_config(&path, &cfg)?;
    if !root {
        rep.folders += 1;
    }
    for r in &f.requests {
        ws.create_request(&path, r)?;
        rep.requests += 1;
    }
    for sub in &f.folders {
        write_folder(ws, &path, sub, rep, false)?;
    }
    Ok(path)
}

// ---------- ajudas comuns ----------

pub(crate) fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// Texto de um valor qualquer (número vira "1", objeto vira JSON).
pub(crate) fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        o => o.to_string(),
    }
}

/// Corpo pelo Content-Type.
pub(crate) fn body_from(mime: &str, text: &str) -> Option<Body> {
    if text.is_empty() {
        return None;
    }
    let m = mime.to_ascii_lowercase();
    if m.contains("json") {
        let pretty = serde_json::from_str::<Value>(text)
            .ok()
            .and_then(|v| serde_json::to_string_pretty(&v).ok())
            .unwrap_or_else(|| text.into());
        Some(Body {
            json: Some(pretty),
            ..Default::default()
        })
    } else if m.contains("x-www-form-urlencoded") {
        let form = text
            .split('&')
            .filter(|p| !p.is_empty())
            .map(|p| {
                let (k, v) = p.split_once('=').unwrap_or((p, ""));
                (pct_decode(k), pct_decode(v))
            })
            .collect();
        Some(Body {
            form: Some(form),
            ..Default::default()
        })
    } else {
        Some(Body {
            text: Some(text.into()),
            ..Default::default()
        })
    }
}

pub(crate) fn pct_decode(s: &str) -> String {
    url::form_urlencoded::parse(format!("a={s}").as_bytes())
        .next()
        .map(|(_, v)| v.into_owned())
        .unwrap_or_else(|| s.into())
}

/// Headers que o Raven (ou o reqwest) põe sozinho.
pub(crate) fn skip_header(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with(':')
        || matches!(
            n.as_str(),
            "host"
                | "content-length"
                | "connection"
                | "accept-encoding"
                | "cookie"
                | "user-agent"
                | "sec-fetch-dest"
                | "sec-fetch-mode"
                | "sec-fetch-site"
                | "sec-ch-ua"
                | "sec-ch-ua-mobile"
                | "sec-ch-ua-platform"
                | "priority"
                | "pragma"
                | "cache-control"
        )
}

/// "POST /users/7" a partir da URL.
pub(crate) fn name_from(method: &str, url: &str) -> String {
    let no_scheme = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let path = no_scheme.find('/').map(|i| &no_scheme[i..]).unwrap_or("/");
    let path = path.split(['?', '#']).next().unwrap_or("/");
    format!("{} {path}", method.to_uppercase())
}

// ---------- HAR ----------

fn har(v: &Value) -> Result<Imported, Error> {
    let mut imp = Imported {
        format: "har",
        root: Folder::new("HAR importado"),
        ..Default::default()
    };
    if let Some(name) = v.pointer("/log/pages/0/title").and_then(Value::as_str)
        && !name.is_empty()
    {
        imp.root.name = name.chars().take(60).collect();
    }
    let mut seen = std::collections::HashSet::new();
    let mut skipped = 0;
    for e in v
        .pointer("/log/entries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let r = &e["request"];
        let url = s(r, "url");
        let method = s(r, "method").to_uppercase();
        // Página, imagem, script, fonte: não é API.
        let res_type = s(e, "_resourceType");
        let mime = e
            .pointer("/response/content/mimeType")
            .and_then(Value::as_str)
            .unwrap_or("");
        let is_static = if res_type.is_empty() {
            [
                "image/",
                "font/",
                "text/css",
                "javascript",
                "text/html",
                "video/",
                "audio/",
            ]
            .iter()
            .any(|m| mime.contains(m))
        } else {
            !matches!(res_type, "xhr" | "fetch")
        };
        if is_static || url.starts_with("data:") || url.is_empty() {
            skipped += 1;
            continue;
        }
        if !seen.insert(format!("{method} {url}")) {
            continue;
        }
        let host = reqwest::Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(String::from))
            .unwrap_or_else(|| "outros".into());
        let mut req = Request {
            name: name_from(&method, url),
            method: method.clone(),
            url: url.into(),
            ..Default::default()
        };
        let mut ctype = String::new();
        for h in r["headers"].as_array().into_iter().flatten() {
            let (k, val) = (s(h, "name"), s(h, "value"));
            if k.eq_ignore_ascii_case("content-type") {
                ctype = val.into();
            }
            if !skip_header(k) && !k.eq_ignore_ascii_case("content-type") {
                req.headers.insert(k.into(), val.into());
            }
        }
        if let Some(pd) = r.get("postData") {
            let mime = s(pd, "mimeType");
            let mime = if mime.is_empty() { &ctype } else { mime };
            req.body = body_from(mime, s(pd, "text"));
            if req.body.is_none()
                && let Some(params) = pd.get("params").and_then(Value::as_array)
            {
                let form: IndexMap<String, String> = params
                    .iter()
                    .map(|p| (s(p, "name").into(), s(p, "value").into()))
                    .collect();
                req.body = Some(Body {
                    form: Some(form),
                    ..Default::default()
                });
            }
        }
        let res = &e["response"];
        let body = res
            .pointer("/content/text")
            .and_then(Value::as_str)
            .unwrap_or("");
        if !body.is_empty() && s(&res["content"], "encoding") != "base64" {
            let mut headers = IndexMap::new();
            if !mime.is_empty() {
                headers.insert("Content-Type".into(), mime.into());
            }
            req.examples.push(Example {
                name: "gravado".into(),
                status: res["status"].as_u64().unwrap_or(200) as u16,
                headers,
                body: body.into(),
                ..Default::default()
            });
        }
        imp.root.sub(&host).requests.push(req);
    }
    if skipped > 0 {
        imp.warnings.push(format!(
            "{skipped} entrada(s) de página, imagem, script ou estilo ficaram de fora"
        ));
    }
    imp.warnings
        .push("cookies do navegador não foram importados (o Raven guarda os seus)".into());
    Ok(imp)
}

// ---------- Insomnia ----------

/// `{{ _.base_url }}` e `{{_.x}}` do Insomnia viram `{{base_url}}`.
fn insomnia_vars(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        match after.find("}}") {
            Some(j) => {
                let inner = after[..j].trim();
                let inner = inner.strip_prefix("_.").unwrap_or(inner);
                out.push_str(&format!("{{{{{inner}}}}}"));
                rest = &after[j + 2..];
            }
            None => {
                out.push_str(&rest[i..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Objeto de ambiente do Insomnia (pode ter objetos dentro) em pares chave/valor.
fn flatten(prefix: &str, v: &Value, out: &mut Vec<(String, String)>) {
    match v {
        Value::Object(m) => {
            for (k, val) in m {
                let key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten(&key, val, out);
            }
        }
        other => out.push((prefix.into(), insomnia_vars(&text_of(other)))),
    }
}

fn insomnia_auth(a: &Value) -> Option<Auth> {
    if a.get("disabled").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let v = |k: &str| insomnia_vars(s(a, k));
    match s(a, "type") {
        "bearer" => Some(Auth::Bearer { token: v("token") }),
        "basic" => Some(Auth::Basic {
            username: v("username"),
            password: v("password"),
        }),
        "apikey" => Some(Auth::ApiKey {
            key: v("key"),
            value: v("value"),
            location: if s(a, "addTo") == "queryParams" {
                ApiKeyIn::Query
            } else {
                ApiKeyIn::Header
            },
        }),
        "oauth2" => Some(Auth::Oauth2 {
            grant: match s(a, "grantType") {
                "password" => crate::OAuthGrant::Password,
                "authorization_code" => crate::OAuthGrant::AuthorizationCode,
                _ => crate::OAuthGrant::ClientCredentials,
            },
            token_url: v("accessTokenUrl"),
            client_id: v("clientId"),
            client_secret: v("clientSecret"),
            scope: v("scope"),
            username: v("username"),
            password: v("password"),
            auth_url: v("authorizationUrl"),
            redirect_uri: v("redirectUrl"),
        }),
        "digest" => Some(Auth::Digest {
            username: v("username"),
            password: v("password"),
        }),
        "iam" => Some(Auth::AwsV4 {
            access_key: v("accessKeyId"),
            secret_key: v("secretAccessKey"),
            region: v("region"),
            service: v("service"),
            session_token: v("sessionToken"),
        }),
        "oauth1" if matches!(s(a, "signatureMethod"), "" | "HMAC-SHA1") => Some(Auth::Oauth1 {
            consumer_key: v("consumerKey"),
            consumer_secret: v("consumerSecret"),
            token: v("tokenKey"),
            token_secret: v("tokenSecret"),
            realm: v("realm"),
        }),
        "none" => Some(Auth::None),
        _ => None,
    }
}

/// Requisição no formato do Insomnia (é igual nas versões 4 e 5).
/// "description" (v4) ou "meta.description" (v5).
fn insomnia_docs(v: &Value) -> String {
    let d = s(v, "description");
    let d = if d.is_empty() {
        v.pointer("/meta/description")
            .and_then(Value::as_str)
            .unwrap_or("")
    } else {
        d
    };
    d.trim().to_string()
}

fn insomnia_request(r: &Value, warnings: &mut Vec<String>) -> Request {
    let method = s(r, "method").to_uppercase();
    let mut req = Request {
        name: s(r, "name").into(),
        method: if method.is_empty() {
            "GET".into()
        } else {
            method
        },
        url: insomnia_vars(s(r, "url")),
        ..Default::default()
    };
    if req.name.is_empty() {
        req.name = name_from(&req.method, &req.url);
    }
    req.docs = insomnia_docs(r);
    let on = |x: &Value| x.get("disabled").and_then(Value::as_bool) != Some(true);
    let mut query = Vec::new();
    for p in r["parameters"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| on(p))
    {
        query.push(format!(
            "{}={}",
            insomnia_vars(s(p, "name")),
            insomnia_vars(&text_of(&p["value"]))
        ));
    }
    if !query.is_empty() {
        let sep = if req.url.contains('?') { '&' } else { '?' };
        req.url = format!("{}{sep}{}", req.url, query.join("&"));
    }
    for p in r["pathParameters"].as_array().into_iter().flatten() {
        req.path_params
            .insert(s(p, "name").into(), insomnia_vars(&text_of(&p["value"])));
    }
    for h in r["headers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|h| on(h))
    {
        let k = s(h, "name");
        if !k.is_empty() && !skip_header(k) && !k.eq_ignore_ascii_case("content-type") {
            req.headers
                .insert(k.into(), insomnia_vars(&text_of(&h["value"])));
        }
    }
    let b = &r["body"];
    let mime = s(b, "mimeType");
    if mime.contains("graphql") {
        let gql: Value = serde_json::from_str(s(b, "text")).unwrap_or(Value::Null);
        req.body = Some(Body {
            graphql: Some(crate::GraphQl {
                query: insomnia_vars(s(&gql, "query")),
                variables: gql
                    .get("variables")
                    .filter(|v| !v.is_null())
                    .map(|v| serde_json::to_string_pretty(v).unwrap_or_default())
                    .unwrap_or_default(),
                operation_name: None,
            }),
            ..Default::default()
        });
    } else if let Some(params) = b.get("params").and_then(Value::as_array) {
        let multipart = mime.contains("multipart");
        if multipart {
            let parts: IndexMap<String, Part> = params
                .iter()
                .filter(|p| on(p))
                .map(|p| {
                    let part = if s(p, "type") == "file" {
                        Part::File {
                            file: s(p, "fileName").into(),
                        }
                    } else {
                        Part::Text(insomnia_vars(s(p, "value")))
                    };
                    (s(p, "name").into(), part)
                })
                .collect();
            req.body = Some(Body {
                multipart: Some(parts),
                ..Default::default()
            });
        } else {
            let form = params
                .iter()
                .filter(|p| on(p))
                .map(|p| (s(p, "name").into(), insomnia_vars(s(p, "value"))))
                .collect();
            req.body = Some(Body {
                form: Some(form),
                ..Default::default()
            });
        }
    } else if !s(b, "fileName").is_empty() {
        req.body = Some(Body {
            binary: Some(s(b, "fileName").into()),
            ..Default::default()
        });
    } else {
        req.body = body_from(mime, &insomnia_vars(s(b, "text")));
    }
    if let Some(a) = r.get("authentication").and_then(insomnia_auth) {
        req.auth = Some(a);
    }
    let has_script = ["preRequestScript", "afterResponseScript"]
        .iter()
        .any(|k| !s(r, k).trim().is_empty())
        || r.pointer("/scripts/preRequest")
            .and_then(Value::as_str)
            .is_some_and(|x| !x.trim().is_empty())
        || r.pointer("/scripts/afterResponse")
            .and_then(Value::as_str)
            .is_some_and(|x| !x.trim().is_empty());
    if has_script {
        warnings.push(format!(
            "{}: os scripts do Insomnia (insomnia.*) não foram importados",
            req.name
        ));
    }
    req
}

fn insomnia_v4(v: &Value) -> Result<Imported, Error> {
    let res: Vec<&Value> = v["resources"].as_array().into_iter().flatten().collect();
    let ws_res = res.iter().find(|r| s(r, "_type") == "workspace").copied();
    let ws_id = ws_res.map(|w| s(w, "_id")).unwrap_or("");
    let mut imp = Imported {
        format: "insomnia",
        root: Folder::new(
            ws_res
                .map(|w| s(w, "name"))
                .filter(|n| !n.is_empty())
                .unwrap_or("Insomnia"),
        ),
        ..Default::default()
    };
    // Árvore pelo parentId.
    fn fill(res: &[&Value], parent: &str, into: &mut Folder, warnings: &mut Vec<String>) {
        let mut kids: Vec<&&Value> = res.iter().filter(|r| s(r, "parentId") == parent).collect();
        kids.sort_by(|a, b| {
            let k = |x: &Value| x["metaSortKey"].as_f64().unwrap_or(0.0);
            k(a).total_cmp(&k(b))
        });
        for r in kids {
            match s(r, "_type") {
                "request_group" => {
                    let mut f = Folder::new(s(r, "name"));
                    f.config.docs = Some(insomnia_docs(r)).filter(|d| !d.is_empty());
                    if let Some(env) = r.get("environment").filter(|e| e.is_object()) {
                        let mut kv = Vec::new();
                        flatten("", env, &mut kv);
                        f.config.variables = kv.into_iter().collect();
                    }
                    if let Some(a) = r.get("authentication").and_then(insomnia_auth) {
                        f.config.auth = Some(a);
                    }
                    for h in r["headers"].as_array().into_iter().flatten() {
                        f.config
                            .headers
                            .insert(s(h, "name").into(), insomnia_vars(s(h, "value")));
                    }
                    fill(res, s(r, "_id"), &mut f, warnings);
                    into.folders.push(f);
                }
                "request" => into.requests.push(insomnia_request(r, warnings)),
                "websocket_request" | "grpc_request" => warnings.push(format!(
                    "{}: requisição {} não importada",
                    s(r, "name"),
                    s(r, "_type")
                )),
                _ => {}
            }
        }
    }
    fill(&res, ws_id, &mut imp.root, &mut imp.warnings);
    // Ambiente base: valores padrão da collection. Sub-ambientes: ambientes do Raven.
    let base = res
        .iter()
        .find(|r| s(r, "_type") == "environment" && s(r, "parentId") == ws_id);
    if let Some(base) = base {
        let mut kv = Vec::new();
        flatten("", &base["data"], &mut kv);
        imp.root.config.variables.extend(kv);
        for e in res
            .iter()
            .filter(|r| s(r, "_type") == "environment" && s(r, "parentId") == s(base, "_id"))
        {
            let mut kv = Vec::new();
            flatten("", &e["data"], &mut kv);
            imp.environments.push(Environment {
                name: s(e, "name").into(),
                variables: kv
                    .into_iter()
                    .map(|(key, value)| EnvVar {
                        key,
                        value,
                        secret: false,
                    })
                    .collect(),
            });
        }
    }
    Ok(imp)
}

fn insomnia_v5(v: &Value) -> Result<Imported, Error> {
    let mut imp = Imported {
        format: "insomnia",
        root: Folder::new(
            Some(s(v, "name"))
                .filter(|n| !n.is_empty())
                .unwrap_or("Insomnia"),
        ),
        ..Default::default()
    };
    fn fill(items: &Value, into: &mut Folder, warnings: &mut Vec<String>) {
        for it in items.as_array().into_iter().flatten() {
            if it.get("children").is_some() {
                let mut f = Folder::new(s(it, "name"));
                f.config.docs = Some(insomnia_docs(it)).filter(|d| !d.is_empty());
                if let Some(env) = it.get("environment").filter(|e| e.is_object()) {
                    let mut kv = Vec::new();
                    flatten("", env, &mut kv);
                    f.config.variables = kv.into_iter().collect();
                }
                if let Some(a) = it.get("authentication").and_then(insomnia_auth) {
                    f.config.auth = Some(a);
                }
                fill(&it["children"], &mut f, warnings);
                into.folders.push(f);
            } else if it.get("url").is_some() {
                into.requests.push(insomnia_request(it, warnings));
            }
        }
    }
    fill(&v["collection"], &mut imp.root, &mut imp.warnings);
    if let Some(env) = v.get("environments") {
        let mut kv = Vec::new();
        flatten("", &env["data"], &mut kv);
        imp.root.config.variables.extend(kv);
        for sub in env["subEnvironments"].as_array().into_iter().flatten() {
            let mut kv = Vec::new();
            flatten("", &sub["data"], &mut kv);
            imp.environments.push(Environment {
                name: s(sub, "name").into(),
                variables: kv
                    .into_iter()
                    .map(|(key, value)| EnvVar {
                        key,
                        value,
                        secret: false,
                    })
                    .collect(),
            });
        }
    }
    Ok(imp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn har_so_api_sem_repetir() {
        let v = json!({"log": {"entries": [
            {"_resourceType": "fetch", "request": {"method": "POST", "url": "https://api.x.com/v1/users?x=1",
              "headers": [{"name": ":authority", "value": "api.x.com"}, {"name": "Authorization", "value": "Bearer t"},
                          {"name": "Content-Type", "value": "application/json"}],
              "postData": {"mimeType": "application/json", "text": "{\"nome\":\"Ana\"}"}},
             "response": {"status": 201, "content": {"mimeType": "application/json", "text": "{\"id\":1}"}}},
            {"_resourceType": "fetch", "request": {"method": "POST", "url": "https://api.x.com/v1/users?x=1", "headers": []},
             "response": {"status": 201, "content": {}}},
            {"_resourceType": "image", "request": {"method": "GET", "url": "https://cdn.x.com/a.png", "headers": []},
             "response": {"status": 200, "content": {"mimeType": "image/png"}}}
        ]}});
        let imp = har(&v).unwrap();
        let f = &imp.root.folders[0];
        assert_eq!((f.name.as_str(), f.requests.len()), ("api.x.com", 1));
        let r = &f.requests[0];
        assert_eq!(r.name, "POST /v1/users");
        assert_eq!(r.headers.len(), 1, "{:?}", r.headers);
        assert!(
            r.body
                .as_ref()
                .unwrap()
                .json
                .as_ref()
                .unwrap()
                .contains("\"nome\": \"Ana\"")
        );
        assert_eq!(r.examples[0].status, 201);
        assert!(imp.warnings[0].starts_with("1 entrada"));
    }

    #[test]
    fn insomnia_auth_extra_e_binario() {
        let a = serde_json::json!({"type": "iam", "accessKeyId": "ak", "secretAccessKey": "{{ _.sk }}",
            "region": "us-east-1", "service": "s3", "sessionToken": ""});
        assert_eq!(
            insomnia_auth(&a),
            Some(Auth::AwsV4 {
                access_key: "ak".into(),
                secret_key: "{{sk}}".into(),
                region: "us-east-1".into(),
                service: "s3".into(),
                session_token: String::new(),
            })
        );
        let a = serde_json::json!({"type": "digest", "username": "u", "password": "p"});
        assert!(matches!(insomnia_auth(&a), Some(Auth::Digest { .. })));
        let a = serde_json::json!({"type": "oauth1", "signatureMethod": "RSA-SHA1"});
        assert_eq!(insomnia_auth(&a), None);
        let r = serde_json::json!({"method": "PUT", "url": "http://h",
            "body": {"mimeType": "application/octet-stream", "fileName": "/tmp/a.bin"}});
        let req = insomnia_request(&r, &mut Vec::new());
        assert_eq!(req.body.unwrap().binary.as_deref(), Some("/tmp/a.bin"));
    }

    #[test]
    fn insomnia_v4_arvore_e_ambientes() {
        let v = json!({"_type": "export", "resources": [
            {"_id": "wrk", "_type": "workspace", "name": "Loja"},
            {"_id": "env", "_type": "environment", "parentId": "wrk", "data": {"base_url": "http://localhost", "auth": {"user": "ana"}}},
            {"_id": "env2", "_type": "environment", "parentId": "env", "name": "Produção", "data": {"base_url": "https://loja.com"}},
            {"_id": "fld", "_type": "request_group", "parentId": "wrk", "name": "Pedidos",
             "authentication": {"type": "bearer", "token": "{{ _.token }}"}},
            {"_id": "r1", "_type": "request", "parentId": "fld", "name": "Criar", "method": "post",
             "url": "{{ _.base_url }}/pedidos", "parameters": [{"name": "dry", "value": "1"}, {"name": "x", "value": "2", "disabled": true}],
             "headers": [{"name": "X-A", "value": "{{_.auth.user}}"}],
             "body": {"mimeType": "application/json", "text": "{\"q\": 1}"}},
            {"_id": "r2", "_type": "request", "parentId": "wrk", "name": "Login", "method": "POST", "url": "{{base_url}}/login",
             "body": {"mimeType": "application/x-www-form-urlencoded", "params": [{"name": "u", "value": "ana"}]}}
        ]});
        let imp = insomnia_v4(&v).unwrap();
        assert_eq!(imp.root.name, "Loja");
        assert_eq!(imp.root.config.variables["auth.user"], "ana");
        let f = &imp.root.folders[0];
        assert_eq!(
            f.config.auth,
            Some(Auth::Bearer {
                token: "{{token}}".into()
            })
        );
        let r = &f.requests[0];
        assert_eq!(r.url, "{{base_url}}/pedidos?dry=1");
        assert_eq!(r.headers["X-A"], "{{auth.user}}");
        assert_eq!(r.method, "POST");
        assert_eq!(
            imp.root.requests[0]
                .body
                .as_ref()
                .unwrap()
                .form
                .as_ref()
                .unwrap()["u"],
            "ana"
        );
        assert_eq!(imp.environments[0].name, "Produção");
    }

    #[test]
    fn insomnia_v5_yaml() {
        let y = r#"
type: collection.insomnia.rest/5.0
name: API
collection:
  - name: Usuários
    children:
      - url: "{{ _.base }}/users"
        name: Listar
        method: GET
environments:
  name: Base
  data:
    base: http://x
  subEnvironments:
    - name: dev
      data:
        base: http://dev
"#;
        let v: Value = serde_yaml_ng::from_str(y).unwrap();
        let imp = insomnia_v5(&v).unwrap();
        assert_eq!(imp.root.folders[0].requests[0].url, "{{base}}/users");
        assert_eq!(imp.root.config.variables["base"], "http://x");
        assert_eq!(imp.environments[0].variables[0].value, "http://dev");
    }

    #[test]
    fn exportacao_completa_do_postman_em_zip() {
        use std::io::Write;
        let dir = crate::testutil::tempdir("dump");
        let ws = Workspace::init(&dir.join("ws"), "W").unwrap();
        let zip_path = dir.join("2026-01-01.zip");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        let opt = zip::write::SimpleFileOptions::default();
        let col = json!({"info": {"name": "Loja", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},
            "item": [{"name": "Pasta", "item": [{"name": "Listar", "request": {"method": "GET", "url": "{{base}}/x"}}]}]});
        let env = json!({"name": "DEV", "_postman_variable_scope": "environment",
            "values": [{"key": "base", "value": "http://dev", "type": "default"}]});
        for (name, v) in [
            ("d/collections/Loja.postman_collection.json", col),
            ("d/environments/DEV.postman_environment.json", env),
            ("d/workspaces.json", json!([{"name": "x"}])),
            (
                "d/packages/auth.json",
                json!({"name": "auth", "script": "module.exports = {}"}),
            ),
        ] {
            z.start_file(name, opt).unwrap();
            z.write_all(v.to_string().as_bytes()).unwrap();
        }
        z.finish().unwrap();
        let rep = import_path(&ws, &zip_path, "").unwrap();
        assert_eq!(
            (rep.kind, rep.collections, rep.environments, rep.requests),
            ("dump", 1, 1, 1)
        );
        assert_eq!(rep.name, "2026-01-01");
        assert_eq!(
            std::fs::read_to_string(ws.root.join("packages/auth.js")).unwrap(),
            "module.exports = {}"
        );
        assert!(rep.warnings.is_empty(), "{:?}", rep.warnings);
        assert_eq!(ws.list_environments().unwrap().len(), 1);
    }

    #[test]
    fn exportacao_vira_um_workspace_por_workspace_do_postman() {
        let dir = crate::testutil::tempdir("export");
        let src = dir.join("2026-01-01");
        std::fs::create_dir_all(src.join("collections")).unwrap();
        std::fs::create_dir_all(src.join("environments")).unwrap();
        let col = |id: &str, name: &str| {
            json!({"info": {"_postman_id": id, "name": name},
            "item": [{"name": "R", "request": {"method": "GET", "url": "http://x"}}]})
        };
        std::fs::write(
            src.join("collections/a.json"),
            col("c1", "Loja").to_string(),
        )
        .unwrap();
        std::fs::write(
            src.join("collections/b.json"),
            col("c2", "Avulsa").to_string(),
        )
        .unwrap();
        std::fs::write(
            src.join("collections/c.json"),
            col("c3", "Monde").to_string(),
        )
        .unwrap();
        std::fs::write(
            src.join("environments/dev.json"),
            json!({"name": "DEV", "_postman_variable_scope": "environment", "values": []})
                .to_string(),
        )
        .unwrap();
        std::fs::write(
            src.join("workspaces.json"),
            json!([
                {"name": "Totvs", "collections": [{"id": "c1"}], "environments": [{"name": "DEV"}]},
                {"name": "Vazio"},
                {"name": "Monde", "collections": [{"id": "c3"}]}
            ])
            .to_string(),
        )
        .unwrap();
        let home = dir.join("Raven");
        let out = import_postman_export(&home, &src).unwrap();
        let resumo: Vec<_> = out
            .iter()
            .map(|w| (w.name.as_str(), w.report.collections, w.report.environments))
            .collect();
        // "Avulsa" não está em nenhum: vai para o Totvs, que é o maior.
        assert_eq!(resumo, [("Totvs", 2, 1), ("Monde", 1, 0)]);
        assert_eq!(out[0].path, home.join("Totvs"));
        assert!(is_postman_export(&src));
    }
}
