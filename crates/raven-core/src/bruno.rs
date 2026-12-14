//! Collection do Bruno: uma pasta com `bruno.json`, arquivos `.bru` (um por
//! requisição) e `environments/*.bru`.

use std::path::Path;

use indexmap::IndexMap;

use crate::import::{Folder, Imported};
use crate::workspace::{EnvVar, Environment};
use crate::{ApiKeyIn, Auth, Body, Error, Part, Request, Scripts};

/// Um bloco `nome { ... }` do arquivo .bru.
#[derive(Debug)]
struct Block {
    name: String,
    /// Linhas de dentro, sem a indentação de 2 espaços.
    lines: Vec<String>,
}

impl Block {
    fn text(&self) -> String {
        self.lines.join("\n")
    }

    /// Pares `chave: valor`; os desligados (`~chave`) ficam de fora.
    fn pairs(&self) -> IndexMap<String, String> {
        self.lines
            .iter()
            .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('~'))
            .filter_map(|l| {
                let (k, v) = l.split_once(':')?;
                Some((k.trim().to_string(), v.trim().to_string()))
            })
            .collect()
    }
}

fn blocks(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut cur: Option<Block> = None;
    for line in text.lines() {
        match &mut cur {
            None => {
                let t = line.trim_end();
                if let Some(name) = t.strip_suffix('{').or_else(|| t.strip_suffix('[')) {
                    cur = Some(Block {
                        name: name.trim().to_string(),
                        lines: Vec::new(),
                    });
                }
            }
            Some(b) => {
                if line == "}" || line == "]" {
                    out.push(cur.take().unwrap());
                } else {
                    b.lines
                        .push(line.strip_prefix("  ").unwrap_or(line).to_string());
                }
            }
        }
    }
    out
}

fn find<'a>(bs: &'a [Block], name: &str) -> Option<&'a Block> {
    bs.iter().find(|b| b.name == name)
}

fn auth_of(bs: &[Block], mode: &str) -> Option<Auth> {
    let p = |name: &str| find(bs, name).map(Block::pairs).unwrap_or_default();
    let g = |m: &IndexMap<String, String>, k: &str| m.get(k).cloned().unwrap_or_default();
    match mode {
        "bearer" => Some(Auth::Bearer {
            token: g(&p("auth:bearer"), "token"),
        }),
        "basic" => {
            let m = p("auth:basic");
            Some(Auth::Basic {
                username: g(&m, "username"),
                password: g(&m, "password"),
            })
        }
        "apikey" => {
            let m = p("auth:apikey");
            Some(Auth::ApiKey {
                key: g(&m, "key"),
                value: g(&m, "value"),
                location: if g(&m, "placement") == "queryparams" {
                    ApiKeyIn::Query
                } else {
                    ApiKeyIn::Header
                },
            })
        }
        "oauth2" => {
            let m = p("auth:oauth2");
            let grant = match g(&m, "grant_type").as_str() {
                "password" => crate::OAuthGrant::Password,
                "authorization_code" => crate::OAuthGrant::AuthorizationCode,
                _ => crate::OAuthGrant::ClientCredentials,
            };
            Some(Auth::Oauth2 {
                grant,
                token_url: g(&m, "access_token_url"),
                client_id: g(&m, "client_id"),
                client_secret: g(&m, "client_secret"),
                scope: g(&m, "scope"),
                username: g(&m, "username"),
                password: g(&m, "password"),
                auth_url: g(&m, "authorization_url"),
                redirect_uri: g(&m, "callback_url"),
            })
        }
        "awsv4" => {
            let m = p("auth:awsv4");
            Some(Auth::AwsV4 {
                access_key: g(&m, "accessKeyId"),
                secret_key: g(&m, "secretAccessKey"),
                region: g(&m, "region"),
                service: g(&m, "service"),
                session_token: g(&m, "sessionToken"),
            })
        }
        "digest" => {
            let m = p("auth:digest");
            Some(Auth::Digest {
                username: g(&m, "username"),
                password: g(&m, "password"),
            })
        }
        "none" => Some(Auth::None),
        _ => None, // inherit
    }
}

fn scripts_of(bs: &[Block], warnings: &mut Vec<String>, who: &str) -> Option<Scripts> {
    let pre = find(bs, "script:pre-request").map(Block::text);
    let mut post = find(bs, "script:post-response").map(Block::text);
    if let Some(t) = find(bs, "tests") {
        post = Some(match post {
            Some(p) => format!("{p}\n\n{}", t.text()),
            None => t.text(),
        });
    }
    if pre.is_none() && post.is_none() {
        return None;
    }
    warnings.push(format!(
        "{who}: scripts e testes do Bruno vieram como estão; troque bru.*, res.getBody() e o chai (to.equal) pela API do Raven"
    ));
    Some(Scripts { pre, post })
}

/// Lê um arquivo .bru de requisição. `None` se não for http/graphql.
fn request(text: &str, file_stem: &str, warnings: &mut Vec<String>) -> Option<(i64, Request)> {
    let bs = blocks(text);
    let meta = find(&bs, "meta").map(Block::pairs).unwrap_or_default();
    let name = meta
        .get("name")
        .cloned()
        .unwrap_or_else(|| file_stem.to_string());
    let seq = meta.get("seq").and_then(|s| s.parse().ok()).unwrap_or(0);
    let kind = meta.get("type").map(String::as_str).unwrap_or("http");
    let methods = ["get", "post", "put", "patch", "delete", "head", "options"];
    let (method, info) = bs
        .iter()
        .find(|b| methods.contains(&b.name.as_str()))
        .map(|b| (b.name.to_uppercase(), b.pairs()))?;
    if kind != "http" && kind != "graphql" {
        warnings.push(format!("{name}: tipo {kind} não importado"));
        return None;
    }
    let mut req = Request {
        name,
        method,
        url: info.get("url").cloned().unwrap_or_default(),
        ..Default::default()
    };
    if let Some(d) = find(&bs, "docs") {
        req.docs = d.lines.join("\n").trim().to_string();
    }
    if let Some(h) = find(&bs, "headers") {
        for (k, v) in h.pairs() {
            if !k.eq_ignore_ascii_case("content-type") {
                req.headers.insert(k, v);
            }
        }
    }
    if let Some(p) = find(&bs, "params:path") {
        req.path_params = p.pairs();
    }
    let body = info.get("body").map(String::as_str).unwrap_or("none");
    req.body = match body {
        "json" => find(&bs, "body:json").map(|b| Body {
            json: Some(b.text()),
            ..Default::default()
        }),
        "text" | "xml" => find(&bs, &format!("body:{body}")).map(|b| Body {
            text: Some(b.text()),
            ..Default::default()
        }),
        "formUrlEncoded" => find(&bs, "body:form-urlencoded").map(|b| Body {
            form: Some(b.pairs()),
            ..Default::default()
        }),
        "multipartForm" => find(&bs, "body:multipart-form").map(|b| Body {
            multipart: Some(
                b.pairs()
                    .into_iter()
                    .map(|(k, v)| {
                        let part = match v.strip_prefix("@file(").and_then(|x| x.strip_suffix(')'))
                        {
                            Some(f) => Part::File { file: f.into() },
                            None => Part::Text(v),
                        };
                        (k, part)
                    })
                    .collect(),
            ),
            ..Default::default()
        }),
        "graphql" => find(&bs, "body:graphql").map(|b| Body {
            graphql: Some(crate::GraphQl {
                query: b.text(),
                variables: find(&bs, "body:graphql:vars")
                    .map(Block::text)
                    .unwrap_or_default(),
                operation_name: None,
            }),
            ..Default::default()
        }),
        _ => None,
    };
    if body == "xml" {
        req.headers
            .insert("Content-Type".into(), "application/xml".into());
    }
    let auth_mode = info.get("auth").map(String::as_str).unwrap_or("inherit");
    req.auth = auth_of(&bs, auth_mode);
    req.scripts = scripts_of(&bs, warnings, &req.name);
    Some((seq, req))
}

fn walk(dir: &Path, into: &mut Folder, warnings: &mut Vec<String>) -> Result<(), Error> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| Error::io(dir, e))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .collect();
    entries.sort();
    let mut reqs: Vec<(i64, Request)> = Vec::new();
    for p in entries {
        let file = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if p.is_dir() {
            if matches!(file, "environments" | "node_modules") || file.starts_with('.') {
                continue;
            }
            let mut f = Folder::new(file);
            // folder.bru: nome, auth, headers e scripts da pasta.
            if let Ok(t) = std::fs::read_to_string(p.join("folder.bru")) {
                let bs = blocks(&t);
                if let Some(n) = find(&bs, "meta").and_then(|m| m.pairs().get("name").cloned()) {
                    f.name = n;
                }
                if let Some(h) = find(&bs, "headers") {
                    f.config.headers = h.pairs();
                }
                if let Some(d) = find(&bs, "docs") {
                    let d = d.lines.join("\n").trim().to_string();
                    f.config.docs = (!d.is_empty()).then_some(d);
                }
                let mode = find(&bs, "auth")
                    .and_then(|a| a.pairs().get("mode").cloned())
                    .unwrap_or_default();
                f.config.auth = auth_of(&bs, &mode);
                f.config.scripts = scripts_of(&bs, warnings, &f.name);
                if let Some(v) = find(&bs, "vars:pre-request") {
                    f.config.variables = v.pairs();
                }
            }
            walk(&p, &mut f, warnings)?;
            into.folders.push(f);
        } else if file.ends_with(".bru") && file != "folder.bru" && file != "collection.bru" {
            let text = std::fs::read_to_string(&p).map_err(|e| Error::io(&p, e))?;
            let stem = file.trim_end_matches(".bru");
            if let Some(r) = request(&text, stem, warnings) {
                reqs.push(r);
            }
        }
    }
    reqs.sort_by_key(|(seq, _)| *seq);
    into.requests.extend(reqs.into_iter().map(|(_, r)| r));
    Ok(())
}

pub fn parse_dir(dir: &Path) -> Result<Imported, Error> {
    let cfg = dir.join("bruno.json");
    let meta: serde_json::Value = std::fs::read_to_string(&cfg)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or_else(|| {
            Error::Other(format!(
                "{} não tem bruno.json: escolha a pasta da collection do Bruno",
                dir.display()
            ))
        })?;
    let name = meta["name"]
        .as_str()
        .filter(|n| !n.is_empty())
        .unwrap_or("Bruno");
    let mut imp = Imported {
        format: "bruno",
        root: Folder::new(name),
        ..Default::default()
    };
    // collection.bru: auth, headers e scripts da collection inteira.
    if let Ok(t) = std::fs::read_to_string(dir.join("collection.bru")) {
        let bs = blocks(&t);
        if let Some(h) = find(&bs, "headers") {
            imp.root.config.headers = h.pairs();
        }
        let mode = find(&bs, "auth")
            .and_then(|a| a.pairs().get("mode").cloned())
            .unwrap_or_default();
        imp.root.config.auth = auth_of(&bs, &mode);
        imp.root.config.scripts = scripts_of(&bs, &mut imp.warnings, name);
    }
    walk(dir, &mut imp.root, &mut imp.warnings)?;
    let envs = dir.join("environments");
    if let Ok(rd) = std::fs::read_dir(&envs) {
        let mut files: Vec<_> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
        files.sort();
        for p in files
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e == "bru"))
        {
            let text = std::fs::read_to_string(&p).map_err(|e| Error::io(&p, e))?;
            let bs = blocks(&text);
            let mut variables: Vec<EnvVar> = find(&bs, "vars")
                .map(Block::pairs)
                .unwrap_or_default()
                .into_iter()
                .map(|(key, value)| EnvVar {
                    key,
                    value,
                    secret: false,
                })
                .collect();
            // vars:secret [ nome ] — o valor fica só na máquina de quem usava.
            for line in find(&bs, "vars:secret")
                .map(|b| b.lines.clone())
                .unwrap_or_default()
            {
                let key = line.trim().trim_end_matches(',').to_string();
                if !key.is_empty() {
                    variables.push(EnvVar {
                        key,
                        value: String::new(),
                        secret: true,
                    });
                }
            }
            let name = p
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("bruno")
                .to_string();
            if variables.iter().any(|v| v.secret) {
                imp.warnings.push(format!(
                    "ambiente {name}: segredos do Bruno vêm vazios; preencha no Raven"
                ));
            }
            imp.environments.push(Environment { name, variables });
        }
    }
    Ok(imp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_aws_e_digest() {
        let bs = blocks(
            "auth:awsv4 {\n  accessKeyId: {{ak}}\n  secretAccessKey: sk\n  sessionToken: \n  service: execute-api\n  region: us-east-1\n  profileName: \n}\n\nauth:digest {\n  username: ana\n  password: {{senha}}\n}\n",
        );
        assert_eq!(
            auth_of(&bs, "awsv4"),
            Some(Auth::AwsV4 {
                access_key: "{{ak}}".into(),
                secret_key: "sk".into(),
                region: "us-east-1".into(),
                service: "execute-api".into(),
                session_token: String::new(),
            })
        );
        assert_eq!(
            auth_of(&bs, "digest"),
            Some(Auth::Digest {
                username: "ana".into(),
                password: "{{senha}}".into(),
            })
        );
    }

    #[test]
    fn collection_do_bruno() {
        let dir = crate::testutil::tempdir("bruno");
        let d = dir.as_path();
        std::fs::write(
            d.join("bruno.json"),
            r#"{"version": "1", "name": "Loja", "type": "collection"}"#,
        )
        .unwrap();
        std::fs::create_dir_all(d.join("Pedidos")).unwrap();
        std::fs::create_dir_all(d.join("environments")).unwrap();
        std::fs::write(
            d.join("Pedidos/folder.bru"),
            "meta {\n  name: Pedidos\n}\n\nauth {\n  mode: bearer\n}\n\nauth:bearer {\n  token: {{token}}\n}\n",
        )
        .unwrap();
        std::fs::write(
            d.join("Pedidos/Criar.bru"),
            r#"meta {
  name: Criar pedido
  type: http
  seq: 2
}

post {
  url: {{base}}/pedidos/:loja
  body: json
  auth: inherit
}

params:path {
  loja: 9
}

headers {
  X-A: 1
  ~X-Off: 2
}

body:json {
  {
    "item": "café"
  }
}

tests {
  test("ok", function() { expect(res.getStatus()).to.equal(201); });
}

docs {
  Cria o pedido. **Precisa** de token.
}
"#,
        )
        .unwrap();
        std::fs::write(
            d.join("Pedidos/Listar.bru"),
            "meta {\n  name: Listar\n  type: http\n  seq: 1\n}\n\nget {\n  url: {{base}}/pedidos\n  body: none\n  auth: none\n}\n",
        )
        .unwrap();
        std::fs::write(
            d.join("environments/dev.bru"),
            "vars {\n  base: http://localhost:3000\n}\nvars:secret [\n  token\n]\n",
        )
        .unwrap();
        let imp = parse_dir(d).unwrap();
        assert_eq!(imp.root.name, "Loja");
        let criar = imp.root.folders[0]
            .requests
            .iter()
            .find(|r| r.name == "Criar pedido")
            .unwrap();
        assert_eq!(criar.docs, "Cria o pedido. **Precisa** de token.");
        let f = &imp.root.folders[0];
        assert_eq!(
            f.config.auth,
            Some(Auth::Bearer {
                token: "{{token}}".into()
            })
        );
        assert_eq!(f.requests[0].name, "Listar", "ordem pelo seq");
        assert_eq!(f.requests[0].auth, Some(Auth::None));
        let c = &f.requests[1];
        assert_eq!(
            (c.method.as_str(), c.url.as_str()),
            ("POST", "{{base}}/pedidos/:loja")
        );
        assert_eq!(c.path_params["loja"], "9");
        assert_eq!(c.headers.len(), 1);
        assert_eq!(
            c.body.as_ref().unwrap().json.as_deref(),
            Some("{\n  \"item\": \"café\"\n}")
        );
        assert!(c.auth.is_none());
        assert!(
            c.scripts
                .as_ref()
                .unwrap()
                .post
                .as_ref()
                .unwrap()
                .contains("getStatus")
        );
        assert_eq!(imp.environments[0].variables.len(), 2);
        assert!(imp.environments[0].variables[1].secret);
    }
}
