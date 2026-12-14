//! Documentação: o Markdown de cada requisição e pasta (campo `docs`) e uma
//! página gerada da collection inteira, em Markdown ou HTML.

use pulldown_cmark::{CowStr, Event, Options, Parser, Tag};

use crate::workspace::{Node, Workspace};
use crate::{Auth, Body, Error, Part, Request};

/// Markdown → HTML seguro: HTML cru vira texto e links `javascript:` somem.
pub fn to_html(md: &str) -> String {
    let opts = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES;
    let safe = |u: CowStr<'_>| -> bool {
        let l = u.trim().to_ascii_lowercase();
        !(l.starts_with("javascript:") || l.starts_with("vbscript:") || l.starts_with("data:text"))
    };
    let events = Parser::new_ext(md, opts).map(|e| match e {
        Event::Html(t) | Event::InlineHtml(t) => Event::Text(t),
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Link {
            link_type,
            dest_url: if safe(dest_url.clone()) {
                dest_url
            } else {
                "#".into()
            },
            title,
            id,
        }),
        Event::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Image {
            link_type,
            dest_url: if safe(dest_url.clone()) {
                dest_url
            } else {
                "".into()
            },
            title,
            id,
        }),
        other => other,
    });
    let mut out = String::new();
    pulldown_cmark::html::push_html(&mut out, events);
    out
}

/// Um item do índice da página.
#[derive(Debug, Clone, serde::Serialize)]
pub struct TocItem {
    pub depth: usize,
    pub title: String,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
}

pub struct Generated {
    pub title: String,
    pub markdown: String,
    pub toc: Vec<TocItem>,
}

fn anchor(prefix: &str, path: &str) -> String {
    let s: String = path
        .trim_end_matches(".yaml")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    format!("{prefix}-{s}")
}

fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

/// Headers com cara de segredo não aparecem na documentação.
fn secret_header(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [
        "authorization",
        "cookie",
        "api-key",
        "apikey",
        "token",
        "secret",
        "password",
    ]
    .iter()
    .any(|k| n.contains(k))
}

fn auth_text(a: &Auth) -> Option<String> {
    Some(match a {
        Auth::Inherit => return None,
        Auth::None => "nenhuma".into(),
        Auth::Bearer { .. } => "Bearer token".into(),
        Auth::Basic { .. } => "Basic (usuário e senha)".into(),
        Auth::ApiKey { key, location, .. } => format!(
            "API key `{key}` {}",
            if matches!(location, crate::model::ApiKeyIn::Query) {
                "na query"
            } else {
                "no header"
            }
        ),
        Auth::Oauth2 { grant, scope, .. } => {
            let g = serde_json::to_value(grant)
                .ok()
                .and_then(|v| v.as_str().map(String::from))
                .unwrap_or_default();
            if scope.is_empty() {
                format!("OAuth 2 ({g})")
            } else {
                format!("OAuth 2 ({g}), escopo `{scope}`")
            }
        }
        Auth::AwsV4 {
            region, service, ..
        } => format!("AWS Signature V4 (`{service}`, região `{region}`)"),
        Auth::Digest { .. } => "Digest (usuário e senha)".into(),
        Auth::Oauth1 { .. } => "OAuth 1.0a (HMAC-SHA1)".into(),
    })
}

fn fence(lang: &str, code: &str) -> String {
    // Cerca maior que qualquer sequência de crases dentro do código.
    let mut ticks = 3;
    let mut run = 0;
    for c in code.chars() {
        if c == '`' {
            run += 1;
            ticks = ticks.max(run + 1);
        } else {
            run = 0;
        }
    }
    let f = "`".repeat(ticks);
    format!("{f}{lang}\n{}\n{f}\n\n", code.trim_end())
}

fn pretty_json(s: &str) -> String {
    serde_json::from_str::<serde_json::Value>(s)
        .ok()
        .and_then(|v| serde_json::to_string_pretty(&v).ok())
        .unwrap_or_else(|| s.to_string())
}

fn body_md(b: &Body) -> String {
    let mut out = String::new();
    if let Some(g) = &b.graphql {
        out.push_str("**Corpo** (GraphQL)\n\n");
        out.push_str(&fence("graphql", &g.query));
        if !g.variables.trim().is_empty() {
            out.push_str(&fence("json", &pretty_json(&g.variables)));
        }
    } else if let Some(j) = &b.json {
        out.push_str("**Corpo** (JSON)\n\n");
        out.push_str(&fence("json", &pretty_json(j)));
    } else if let Some(t) = &b.text {
        out.push_str("**Corpo**\n\n");
        out.push_str(&fence("", t));
    } else if let Some(f) = &b.form {
        out.push_str("**Corpo** (formulário)\n\n| Campo | Valor |\n|---|---|\n");
        for (k, v) in f {
            out.push_str(&format!("| `{}` | {} |\n", cell(k), cell(v)));
        }
        out.push('\n');
    } else if let Some(m) = &b.multipart {
        out.push_str("**Corpo** (multipart)\n\n| Campo | Valor |\n|---|---|\n");
        for (k, v) in m {
            let v = match v {
                Part::Text(t) => cell(t),
                Part::File { .. } => "*arquivo*".into(),
            };
            out.push_str(&format!("| `{}` | {v} |\n", cell(k)));
        }
        out.push('\n');
    }
    out
}

fn request_md(ws: &Workspace, path: &str, r: &Request, depth: usize) -> String {
    let h = "#".repeat((depth + 2).min(6));
    let method = r.method.to_uppercase();
    let mut out = format!(
        "{h} `{method}` {} {{#{} .m-{}}}\n\n",
        r.name.trim(),
        anchor("r", path),
        method.to_ascii_lowercase()
    );
    out.push_str(&format!("`{method} {}`\n\n", r.url));
    if !r.docs.trim().is_empty() {
        out.push_str(r.docs.trim());
        out.push_str("\n\n");
    }
    let auth = match &r.auth {
        Some(a) if !matches!(a, Auth::Inherit) => auth_text(a),
        _ => ws
            .inherited(path)
            .ok()
            .and_then(|i| i.auth)
            .and_then(|(a, from)| {
                // `from` é o caminho da pasta; mostra o nome dela.
                let name = ws
                    .folder_config(&from)
                    .ok()
                    .and_then(|c| c.name)
                    .unwrap_or_else(|| from.rsplit('/').next().unwrap_or(&from).to_string());
                auth_text(&a).map(|t| format!("{t} (da pasta {name})"))
            }),
    };
    if let Some(a) = auth {
        out.push_str(&format!("**Autenticação:** {a}\n\n"));
    }
    // Parâmetros: caminho e query.
    let mut params: Vec<(String, &str, String)> = r
        .path_params
        .iter()
        .map(|(k, v)| (k.clone(), "caminho", v.clone()))
        .collect();
    if let Some((_, q)) = r.url.split_once('?') {
        for pair in q.split('&').filter(|p| !p.is_empty()) {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            params.push((k.into(), "query", v.into()));
        }
    }
    if !params.is_empty() {
        out.push_str("| Parâmetro | Onde | Exemplo |\n|---|---|---|\n");
        for (k, at, v) in params {
            out.push_str(&format!("| `{}` | {at} | {} |\n", cell(&k), cell(&v)));
        }
        out.push('\n');
    }
    if !r.headers.is_empty() {
        out.push_str("**Headers**\n\n| Nome | Valor |\n|---|---|\n");
        for (k, v) in &r.headers {
            let v = if secret_header(k) {
                "•••".into()
            } else {
                cell(v)
            };
            out.push_str(&format!("| `{}` | {v} |\n", cell(k)));
        }
        out.push('\n');
    }
    if let Some(b) = &r.body {
        out.push_str(&body_md(b));
    }
    for ex in &r.examples {
        let name = if ex.name.is_empty() {
            String::new()
        } else {
            format!(" · {}", ex.name)
        };
        out.push_str(&format!("**Resposta `{}`**{name}\n\n", ex.status));
        if !ex.body.trim().is_empty() {
            let json = ex.body.trim_start().starts_with(['{', '[']);
            out.push_str(&fence(
                if json { "json" } else { "" },
                &if json {
                    pretty_json(&ex.body)
                } else {
                    ex.body.clone()
                },
            ));
        }
    }
    out
}

fn walk(ws: &Workspace, nodes: &[Node], depth: usize, md: &mut String, toc: &mut Vec<TocItem>) {
    for n in nodes {
        match n {
            Node::Folder {
                name,
                path,
                children,
            } => {
                let id = anchor("f", path);
                let h = "#".repeat((depth + 2).min(6));
                md.push_str(&format!("{h} {name} {{#{id}}}\n\n"));
                if let Some(d) = ws.folder_config(path).ok().and_then(|c| c.docs)
                    && !d.trim().is_empty()
                {
                    md.push_str(d.trim());
                    md.push_str("\n\n");
                }
                toc.push(TocItem {
                    depth,
                    title: name.clone(),
                    id,
                    method: None,
                });
                walk(ws, children, depth + 1, md, toc);
            }
            Node::Request { path, .. } => {
                let Ok(r) = ws.read_request(path) else {
                    continue;
                };
                md.push_str(&request_md(ws, path, &r, depth));
                toc.push(TocItem {
                    depth,
                    title: r.name.clone(),
                    id: anchor("r", path),
                    method: Some(r.method.to_uppercase()),
                });
            }
        }
    }
}

fn find<'a>(nodes: &'a [Node], target: &str) -> Option<&'a Node> {
    for n in nodes {
        match n {
            Node::Folder { path, children, .. } => {
                if path == target {
                    return Some(n);
                }
                if let Some(f) = find(children, target) {
                    return Some(f);
                }
            }
            Node::Request { path, .. } if path == target => return Some(n),
            _ => {}
        }
    }
    None
}

/// Documentação de uma pasta ("" = o workspace inteiro) ou de uma requisição.
pub fn generate(ws: &Workspace, target: &str) -> Result<Generated, Error> {
    let tree = ws.tree()?;
    let mut md = String::new();
    let mut toc = Vec::new();
    let title;
    if target.is_empty() {
        title = ws.config.name.clone();
        md.push_str(&format!("# {title}\n\n"));
        walk(ws, &tree, 0, &mut md, &mut toc);
    } else {
        match find(&tree, target) {
            Some(Node::Folder { name, children, .. }) => {
                title = name.clone();
                md.push_str(&format!("# {title}\n\n"));
                if let Some(d) = ws.folder_config(target).ok().and_then(|c| c.docs)
                    && !d.trim().is_empty()
                {
                    md.push_str(d.trim());
                    md.push_str("\n\n");
                }
                walk(ws, children, 0, &mut md, &mut toc);
            }
            Some(Node::Request { path, .. }) => {
                let r = ws.read_request(path)?;
                title = r.name.clone();
                md.push_str(&request_md(ws, path, &r, 0));
            }
            None => return Err(Error::NotFound(target.into())),
        }
    }
    Ok(Generated {
        title,
        markdown: md,
        toc,
    })
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Página HTML sozinha (CSS embutido, tema claro e escuro, índice ao lado).
pub fn page(g: &Generated) -> String {
    let mut nav = String::new();
    for t in &g.toc {
        let m = t
            .method
            .as_deref()
            .map(|m| {
                format!(
                    "<b class=\"m m-{}\">{}</b>",
                    m.to_ascii_lowercase(),
                    esc(if m == "DELETE" { "DEL" } else { m })
                )
            })
            .unwrap_or_default();
        nav.push_str(&format!(
            "<a href=\"#{}\" style=\"padding-left:{}px\" class=\"{}\">{m}{}</a>\n",
            esc(&t.id),
            10 + t.depth * 14,
            if t.method.is_some() { "req" } else { "folder" },
            esc(&t.title)
        ));
    }
    format!(
        r#"<!DOCTYPE html>
<html lang="pt-BR">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="generator" content="Raven">
<title>{title}</title>
<style>{CSS}</style>
</head>
<body>
<nav><div class="brand">{title}</div>
{nav}</nav>
<main>
{body}
<footer>Gerado pelo Raven.</footer>
</main>
</body>
</html>
"#,
        title = esc(&g.title),
        body = to_html(&g.markdown),
    )
}

const CSS: &str = r#"
:root{--bg:#fff;--fg:#1d1d22;--muted:#6b6b76;--line:#e6e6ea;--code:#f5f5f7;--accent:#c4232f;
--get:#1f8a46;--post:#a86a00;--put:#2463c4;--patch:#7a4fc4;--delete:#c4232f;}
@media (prefers-color-scheme:dark){:root{--bg:#141417;--fg:#e8e8ec;--muted:#9a9aa6;--line:#2a2a31;--code:#1d1d22;--accent:#ff5c6c;
--get:#5fd38a;--post:#f0b24a;--put:#6ea8ff;--patch:#b493ff;--delete:#ff5c6c;}}
*{box-sizing:border-box}
body{margin:0;display:grid;grid-template-columns:270px minmax(0,1fr);background:var(--bg);color:var(--fg);
font:15px/1.6 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}
nav{position:sticky;top:0;height:100vh;overflow:auto;border-right:1px solid var(--line);padding:18px 8px;font-size:13.5px}
nav .brand{font-weight:700;font-size:15px;padding:0 10px 12px}
nav a{display:flex;gap:8px;align-items:center;padding:4px 10px;border-radius:6px;color:inherit;text-decoration:none;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
nav a:hover{background:var(--code)}
nav a.folder{font-weight:600;margin-top:6px}
nav .m{font:700 10px ui-monospace,monospace;width:34px;flex:none}
main{max-width:900px;padding:28px 40px 60px}
h1{font-size:28px;margin:0 0 12px}
h2,h3,h4,h5,h6{margin:36px 0 10px;scroll-margin-top:16px}
h2{font-size:21px;padding-bottom:6px;border-bottom:1px solid var(--line)}
h3,h4,h5,h6{font-size:17px}
h1 code,h2 code,h3 code,h4 code,h5 code,h6 code{font-size:.8em;padding:2px 6px;margin-right:4px}
.m-get code,.m.m-get{color:var(--get)}.m-post code,.m.m-post{color:var(--post)}.m-put code,.m.m-put{color:var(--put)}
.m-patch code,.m.m-patch{color:var(--patch)}.m-delete code,.m.m-delete{color:var(--delete)}
code{font:13px ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;background:var(--code);padding:1px 5px;border-radius:4px}
pre{background:var(--code);border:1px solid var(--line);border-radius:8px;padding:12px 14px;overflow:auto}
pre code{padding:0;background:none}
table{border-collapse:collapse;margin:8px 0 16px;font-size:14px}
th,td{border:1px solid var(--line);padding:5px 10px;text-align:left;vertical-align:top}
th{background:var(--code)}
a{color:var(--accent)}
blockquote{margin:0;padding:2px 14px;border-left:3px solid var(--line);color:var(--muted)}
footer{margin-top:48px;color:var(--muted);font-size:13px}
@media (max-width:760px){body{display:block}nav{position:static;height:auto;border:0;border-bottom:1px solid var(--line)}main{padding:20px}}
@media print{nav{display:none}body{display:block}}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Example;

    #[test]
    fn markdown_sem_html_nem_javascript() {
        let h = to_html(
            "**oi** <script>alert(1)</script> [x](javascript:alert(1)) [ok](https://a.dev)\n\n| a | b |\n|---|---|\n| 1 | 2 |",
        );
        assert!(h.contains("<strong>oi</strong>"));
        assert!(!h.contains("<script>"), "{h}");
        assert!(h.contains("&lt;script&gt;"));
        assert!(h.contains(r##"href="#""##) && h.contains("https://a.dev"));
        assert!(h.contains("<table>"));
    }

    #[test]
    fn gera_a_pagina_da_collection() {
        let dir = crate::testutil::tempdir("docs");
        let ws = Workspace::init(&dir, "Loja").unwrap();
        let folder = ws.create_folder("", "Produtos").unwrap();
        let mut cfg = ws.folder_config(&folder).unwrap();
        cfg.docs = Some("Tudo sobre **produtos**.".into());
        cfg.auth = Some(Auth::Bearer {
            token: "segredo-123".into(),
        });
        ws.write_folder_config(&folder, &cfg).unwrap();
        let mut r = Request {
            name: "Buscar produto".into(),
            method: "GET".into(),
            url: "{{base_url}}/produtos/:id?campos=nome|preco".into(),
            docs: "Devolve um produto.\n\n> Cache de 60 s.".into(),
            ..Default::default()
        };
        r.path_params.insert("id".into(), "42".into());
        r.headers
            .insert("Authorization".into(), "Bearer abc".into());
        r.headers.insert("Accept".into(), "application/json".into());
        r.examples.push(Example {
            name: "Achou".into(),
            status: 200,
            headers: Default::default(),
            body: r#"{"id":42}"#.into(),
            ..Default::default()
        });
        let p = ws.create_request(&folder, &r).unwrap();

        let g = generate(&ws, "").unwrap();
        let md = &g.markdown;
        assert!(md.starts_with("# Loja\n"));
        assert!(md.contains("## Produtos {#f-produtos}"));
        assert!(md.contains("Tudo sobre **produtos**."));
        assert!(md.contains("### `GET` Buscar produto {#r-"), "{md}");
        assert!(md.contains("Bearer token (da pasta Produtos)"));
        assert!(md.contains("| `id` | caminho | 42 |"));
        assert!(md.contains("| `campos` | query | nome\\|preco |"));
        assert!(md.contains("| `Authorization` | ••• |"));
        assert!(!md.contains("segredo-123") && !md.contains("Bearer abc"));
        assert!(md.contains("**Resposta `200`** · Achou"));
        assert!(md.contains("\"id\": 42"));
        assert_eq!(g.toc.len(), 2);
        assert_eq!(g.toc[1].method.as_deref(), Some("GET"));

        let html = page(&g);
        assert!(
            html.contains("<h3 id=\"r-") && html.contains("class=\"m-get\""),
            "{html}"
        );
        assert!(html.contains("<blockquote>"));
        assert!(html.contains("<b class=\"m m-get\">GET</b>Buscar produto"));

        let one = generate(&ws, &p).unwrap();
        assert_eq!(one.title, "Buscar produto");
        assert!(generate(&ws, "nada").is_err());
    }
}
