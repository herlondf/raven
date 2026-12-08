//! Comando `curl` (como o "Copy as cURL" do navegador) para `Request`, e volta.

use indexmap::IndexMap;

use crate::{Auth, Body, Error, Part, Request};

/// Entende um comando curl. Aceita quebras de linha com `\` (bash) ou `^` (cmd),
/// aspas simples e duplas e as opções mais comuns; as outras são ignoradas.
pub fn parse(cmd: &str) -> Result<Request, Error> {
    let words = split_words(cmd)?;
    let mut it = words.into_iter().peekable();
    match it.next() {
        Some(w) if w == "curl" || w.ends_with("/curl") || w.eq_ignore_ascii_case("curl.exe") => {}
        _ => return Err(Error::Other("não parece um comando curl".into())),
    }
    let mut req = Request::default();
    let mut method: Option<String> = None;
    let mut data: Vec<String> = Vec::new();
    let mut form: IndexMap<String, Part> = IndexMap::new();
    let mut get = false;
    let mut url: Option<String> = None;

    while let Some(w) = it.next() {
        // --opcao=valor
        let (flag, inline) = match w.split_once('=') {
            Some((f, v)) if w.starts_with("--") => (f.to_string(), Some(v.to_string())),
            _ => (w.clone(), None),
        };
        let value =
            |it: &mut std::iter::Peekable<std::vec::IntoIter<String>>| -> Result<String, Error> {
                if let Some(v) = &inline {
                    return Ok(v.clone());
                }
                it.next()
                    .ok_or_else(|| Error::Other(format!("{flag} sem valor")))
            };
        match flag.as_str() {
            "-X" | "--request" => method = Some(value(&mut it)?.to_uppercase()),
            "-H" | "--header" => {
                let h = value(&mut it)?;
                if let Some((k, v)) = h.split_once(':') {
                    req.headers.insert(k.trim().into(), v.trim().into());
                }
            }
            "-d" | "--data" | "--data-raw" | "--data-binary" | "--data-ascii" | "--json" => {
                let v = value(&mut it)?;
                if flag == "--json" {
                    req.headers
                        .entry("Content-Type".into())
                        .or_insert("application/json".into());
                    req.headers
                        .entry("Accept".into())
                        .or_insert("application/json".into());
                }
                data.push(v);
            }
            "--data-urlencode" => {
                let v = value(&mut it)?;
                data.push(match v.split_once('=') {
                    Some((k, val)) => format!("{k}={}", urlencode(val)),
                    None => urlencode(&v),
                });
            }
            "-F" | "--form" | "--form-string" => {
                let v = value(&mut it)?;
                if let Some((k, val)) = v.split_once('=') {
                    let part = match val.strip_prefix('@') {
                        Some(file) if flag != "--form-string" => Part::File {
                            file: file.split(';').next().unwrap_or(file).into(),
                        },
                        _ => Part::Text(val.into()),
                    };
                    form.insert(k.into(), part);
                }
            }
            "-u" | "--user" => {
                let v = value(&mut it)?;
                let (u, p) = v.split_once(':').unwrap_or((&v, ""));
                req.auth = Some(Auth::Basic {
                    username: u.into(),
                    password: p.into(),
                });
            }
            "-A" | "--user-agent" => {
                let v = value(&mut it)?;
                req.headers.insert("User-Agent".into(), v);
            }
            "-e" | "--referer" => {
                let v = value(&mut it)?;
                req.headers.insert("Referer".into(), v);
            }
            "-b" | "--cookie" => {
                let v = value(&mut it)?;
                req.headers.insert("Cookie".into(), v);
            }
            "--url" => url = Some(value(&mut it)?),
            "-G" | "--get" => get = true,
            "-I" | "--head" => method = Some("HEAD".into()),
            // Opções com valor que não mudam a requisição.
            "-o" | "--output" | "-m" | "--max-time" | "--connect-timeout" | "-w"
            | "--write-out" | "-x" | "--proxy" | "--retry" | "-c" | "--cookie-jar" | "--cert"
            | "--key" | "--cacert" => {
                let _ = value(&mut it)?;
            }
            f if f.starts_with('-') => {} // -s, -L, -k, --compressed, -i, -v...
            _ => {
                if url.is_none() {
                    url = Some(w);
                }
            }
        }
    }

    req.url = url.ok_or_else(|| Error::Other("o curl não tem URL".into()))?;
    if get && !data.is_empty() {
        let sep = if req.url.contains('?') { '&' } else { '?' };
        req.url = format!("{}{sep}{}", req.url, data.join("&"));
        data.clear();
    }
    let has_body = !data.is_empty() || !form.is_empty();
    req.method = method.unwrap_or_else(|| {
        if has_body {
            "POST".into()
        } else {
            "GET".into()
        }
    });

    if !form.is_empty() {
        req.body = Some(Body {
            multipart: Some(form),
            ..Default::default()
        });
    } else if !data.is_empty() {
        let text = data.join("&");
        let ctype = req
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.to_ascii_lowercase());
        let json_like = serde_json::from_str::<serde_json::Value>(&text)
            .is_ok_and(|v| v.is_object() || v.is_array());
        req.body = Some(
            if ctype.as_deref().is_some_and(|c| c.contains("json"))
                || (ctype.is_none() && json_like)
            {
                let pretty = serde_json::from_str::<serde_json::Value>(&text)
                    .ok()
                    .and_then(|v| serde_json::to_string_pretty(&v).ok())
                    .unwrap_or(text);
                Body {
                    json: Some(pretty),
                    ..Default::default()
                }
            } else if ctype
                .as_deref()
                .is_none_or(|c| c.contains("x-www-form-urlencoded"))
                && text.contains('=')
            {
                let mut f = IndexMap::new();
                for pair in text.split('&').filter(|p| !p.is_empty()) {
                    let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                    f.insert(urldecode(k), urldecode(v));
                }
                Body {
                    form: Some(f),
                    ..Default::default()
                }
            } else {
                Body {
                    text: Some(text),
                    ..Default::default()
                }
            },
        );
        // O Raven põe o Content-Type certo sozinho para json e form.
        if req
            .body
            .as_ref()
            .is_some_and(|b| b.json.is_some() || b.form.is_some())
        {
            req.headers.retain(|k, v| {
                !(k.eq_ignore_ascii_case("content-type")
                    && (v.contains("json") || v.contains("x-www-form-urlencoded")))
            });
        }
    }
    req.name = name_from_url(&req.method, &req.url);
    Ok(req)
}

/// "POST /users/7" a partir da URL.
fn name_from_url(method: &str, url: &str) -> String {
    let no_scheme = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let path = no_scheme.find('/').map(|i| &no_scheme[i..]).unwrap_or("/");
    let path = path.split(['?', '#']).next().unwrap_or("/");
    format!("{method} {path}")
}

/// Palavras como o shell separaria (bash ou cmd do Windows, o básico).
fn split_words(cmd: &str) -> Result<Vec<String>, Error> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut has = false;
    let mut chars = cmd.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                has = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(ch) => cur.push(ch),
                        None => return Err(Error::Other("aspas simples sem fechar".into())),
                    }
                }
            }
            '"' => {
                has = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(n @ ('"' | '\\' | '$' | '`')) => cur.push(n),
                            Some('\n') => {}
                            Some(n) => {
                                cur.push('\\');
                                cur.push(n);
                            }
                            None => break,
                        },
                        Some(ch) => cur.push(ch),
                        None => return Err(Error::Other("aspas duplas sem fechar".into())),
                    }
                }
            }
            '\\' | '^' if matches!(chars.peek(), Some('\n') | Some('\r')) => {
                while matches!(chars.peek(), Some('\n') | Some('\r')) {
                    chars.next();
                }
            }
            '\\' => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                    has = true;
                }
            }
            // $'...' do bash (o Chrome usa quando há caracteres especiais).
            '$' if chars.peek() == Some(&'\'') => {}
            c if c.is_whitespace() => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            c => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has {
        out.push(cur);
    }
    Ok(out)
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn urldecode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => match u8::from_str_radix(&s[i + 1..i + 3], 16) {
                Ok(v) => {
                    out.push(v);
                    i += 2;
                }
                Err(_) => out.push(b'%'),
            },
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copia_do_navegador() {
        let r = parse(
            r#"curl 'https://api.exemplo.com/v1/users?page=2' \
  -H 'accept: application/json' \
  -H 'authorization: Bearer abc' \
  --data-raw '{"nome":"Ana","idade":30}' \
  --compressed"#,
        )
        .unwrap();
        assert_eq!(r.method, "POST");
        assert_eq!(r.url, "https://api.exemplo.com/v1/users?page=2");
        assert_eq!(r.headers["authorization"], "Bearer abc");
        assert!(r.body.unwrap().json.unwrap().contains("\"nome\": \"Ana\""));
        assert_eq!(r.name, "POST /v1/users");
    }

    #[test]
    fn form_multipart_usuario_e_metodo() {
        let r = parse("curl -X PUT -u ana:s3nha -d a=1 -d 'b=dois+tres' http://x/y").unwrap();
        assert_eq!(r.method, "PUT");
        assert_eq!(
            r.auth,
            Some(Auth::Basic {
                username: "ana".into(),
                password: "s3nha".into()
            })
        );
        let f = r.body.unwrap().form.unwrap();
        assert_eq!((f["a"].as_str(), f["b"].as_str()), ("1", "dois tres"));

        let r =
            parse(r#"curl http://x/up -F "foto=@/tmp/a.png;type=image/png" -F nome=Ana"#).unwrap();
        let m = r.body.unwrap().multipart.unwrap();
        assert_eq!(
            m["foto"],
            Part::File {
                file: "/tmp/a.png".into()
            }
        );
        assert_eq!(m["nome"], Part::Text("Ana".into()));
        assert_eq!(r.method, "POST");
    }

    #[test]
    fn get_com_dados_e_cmd_do_windows() {
        let r = parse("curl -G https://x/busca --data-urlencode 'q=a b' -d n=1").unwrap();
        assert_eq!(
            (r.method.as_str(), r.url.as_str()),
            ("GET", "https://x/busca?q=a%20b&n=1")
        );
        let r = parse("curl.exe \"https://x/a\" ^\n -H \"X-A: 1\"").unwrap();
        assert_eq!(r.headers["X-A"], "1");
        assert!(parse("wget http://x").is_err());
        assert!(parse("curl -s").is_err());
    }
}
