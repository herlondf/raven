//! Gera código que faz a mesma requisição: curl, JavaScript (fetch), Python
//! (requests), Go (net/http) e Rust (reqwest). Recebe a requisição já pronta
//! (variáveis trocadas, headers da pasta e auth aplicados).

use crate::{Auth, Body, Error, Part, Request};

pub const LANGS: &[(&str, &str)] = &[
    ("curl", "cURL"),
    ("fetch", "JavaScript (fetch)"),
    ("python", "Python (requests)"),
    ("go", "Go (net/http)"),
    ("rust", "Rust (reqwest)"),
];

pub fn generate(req: &Request, lang: &str) -> Result<String, Error> {
    let code = match lang {
        "curl" => curl(req),
        "fetch" => fetch(req),
        "python" => python(req),
        "go" => go(req),
        "rust" => rust(req),
        other => return Err(Error::Other(format!("linguagem desconhecida: {other}"))),
    };
    // Auth que o Raven assina no envio: o código não reproduz a assinatura
    // (no curl, SigV4 e Digest têm opção própria).
    let note = match &req.auth {
        Some(Auth::AwsV4 { .. }) if lang != "curl" => Some("AWS Signature V4"),
        Some(Auth::Digest { .. }) if lang != "curl" => Some("Digest"),
        Some(Auth::Oauth1 { .. }) => Some("OAuth 1.0a"),
        _ => None,
    };
    Ok(match note {
        Some(n) => {
            let c = if matches!(lang, "curl" | "python") {
                "#"
            } else {
                "//"
            };
            format!("{c} Auth {n}: o Raven assina no envio; acrescente a assinatura aqui.\n{code}")
        }
        None => code,
    })
}

/// Caminho do arquivo do corpo binário.
fn binary(req: &Request) -> Option<&str> {
    req.body.as_ref()?.binary.as_deref()
}

/// Corpo como texto e o Content-Type que ele pede (se a requisição não tiver um).
fn body_text(body: &Option<Body>) -> Option<(String, &'static str)> {
    let b = body.as_ref()?;
    if let Some(j) = &b.json {
        // Compacta o JSON quando dá (fica melhor numa linha de código).
        let compact = serde_json::from_str::<serde_json::Value>(j)
            .map(|v| v.to_string())
            .unwrap_or_else(|_| j.clone());
        return Some((compact, "application/json"));
    }
    if let Some(t) = &b.text {
        return Some((t.clone(), "text/plain"));
    }
    if let Some(f) = &b.form {
        let s = f
            .iter()
            .map(|(k, v)| format!("{}={}", enc(k), enc(v)))
            .collect::<Vec<_>>()
            .join("&");
        return Some((s, "application/x-www-form-urlencoded"));
    }
    None
}

fn headers_with_type(req: &Request) -> Vec<(String, String)> {
    let mut h: Vec<(String, String)> = req
        .headers
        .iter()
        .filter(|(k, _)| !k.trim().is_empty())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if let Some((_, ctype)) = body_text(&req.body)
        && !h
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("content-type"))
    {
        h.push(("Content-Type".into(), ctype.into()));
    }
    if let Some(f) = binary(req)
        && !h
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("content-type"))
    {
        h.push(("Content-Type".into(), crate::model::mime_for(f)));
    }
    h
}

fn multipart(req: &Request) -> Option<&indexmap::IndexMap<String, Part>> {
    req.body.as_ref()?.multipart.as_ref()
}

fn method(req: &Request) -> String {
    let m = req.method.trim().to_uppercase();
    if m.is_empty() { "GET".into() } else { m }
}

// ---------- curl ----------

fn sh(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=@%+,".contains(c))
    {
        return s.into();
    }
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn curl(req: &Request) -> String {
    let m = method(req);
    let mut parts = vec![format!("curl {}", sh(&req.url))];
    let has_body =
        body_text(&req.body).is_some() || multipart(req).is_some() || binary(req).is_some();
    if m != "GET" && !(m == "POST" && has_body) {
        parts.push(format!("-X {m}"));
    }
    match &req.auth {
        Some(Auth::AwsV4 {
            access_key,
            secret_key,
            region,
            service,
            session_token,
        }) => {
            parts.push(format!(
                "--aws-sigv4 {}",
                sh(&format!("aws:amz:{region}:{service}"))
            ));
            parts.push(format!(
                "--user {}",
                sh(&format!("{access_key}:{secret_key}"))
            ));
            if !session_token.is_empty() {
                parts.push(format!(
                    "-H {}",
                    sh(&format!("X-Amz-Security-Token: {session_token}"))
                ));
            }
        }
        Some(Auth::Digest { username, password }) => {
            parts.push("--digest".into());
            parts.push(format!("-u {}", sh(&format!("{username}:{password}"))));
        }
        _ => {}
    }
    let skip_ctype = multipart(req).is_some();
    for (k, v) in headers_with_type(req) {
        if skip_ctype && k.eq_ignore_ascii_case("content-type") {
            continue;
        }
        parts.push(format!("-H {}", sh(&format!("{k}: {v}"))));
    }
    if let Some((b, _)) = body_text(&req.body) {
        parts.push(format!("--data-raw {}", sh(&b)));
    }
    if let Some(f) = binary(req) {
        parts.push(format!("--data-binary {}", sh(&format!("@{f}"))));
    }
    if let Some(mp) = multipart(req) {
        for (k, p) in mp {
            parts.push(match p {
                Part::Text(v) => format!("-F {}", sh(&format!("{k}={v}"))),
                Part::File { file } => format!("-F {}", sh(&format!("{k}=@{file}"))),
            });
        }
    }
    parts.join(" \\\n  ")
}

// ---------- JavaScript ----------

fn js(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}

fn fetch(req: &Request) -> String {
    let m = method(req);
    let mut out = String::new();
    let mut opts = vec![format!("  method: {},", js(&m))];
    let skip_ctype = multipart(req).is_some();
    let hs: Vec<_> = headers_with_type(req)
        .into_iter()
        .filter(|(k, _)| !(skip_ctype && k.eq_ignore_ascii_case("content-type")))
        .collect();
    if !hs.is_empty() {
        opts.push("  headers: {".into());
        for (k, v) in hs {
            opts.push(format!("    {}: {},", js(&k), js(&v)));
        }
        opts.push("  },".into());
    }
    if let Some(mp) = multipart(req) {
        out.push_str("const form = new FormData();\n");
        for (k, p) in mp {
            match p {
                Part::Text(v) => out.push_str(&format!("form.append({}, {});\n", js(k), js(v))),
                Part::File { file } => out.push_str(&format!(
                    "form.append({}, fileInput.files[0]); // {}\n",
                    js(k),
                    file
                )),
            }
        }
        out.push('\n');
        opts.push("  body: form,".into());
    } else if let Some(f) = binary(req) {
        opts.push(format!("  body: fileInput.files[0], // {f}"));
    } else if let Some((b, ctype)) = body_text(&req.body) {
        if ctype == "application/json" {
            opts.push(format!("  body: JSON.stringify({b}),"));
        } else {
            opts.push(format!("  body: {},", js(&b)));
        }
    }
    out.push_str(&format!(
        "const res = await fetch({}, {{\n{}\n}});\nconsole.log(res.status, await res.text());\n",
        js(&req.url),
        opts.join("\n")
    ));
    out
}

// ---------- Python ----------

fn py(s: &str) -> String {
    // repr de str do Python: aspas duplas e escapes de JSON servem.
    serde_json::to_string(s).unwrap()
}

fn python(req: &Request) -> String {
    let m = method(req).to_lowercase();
    let mut out = String::from("import requests\n\n");
    let skip_ctype = multipart(req).is_some()
        || body_text(&req.body)
            .is_some_and(|(_, t)| t == "application/json" || t.contains("urlencoded"));
    let hs: Vec<_> = req
        .headers
        .iter()
        .filter(|(k, _)| !k.trim().is_empty())
        .filter(|(k, _)| !(skip_ctype && k.eq_ignore_ascii_case("content-type")))
        .collect();
    let mut args = vec![py(&req.url)];
    if !hs.is_empty() {
        out.push_str("headers = {\n");
        for (k, v) in hs {
            out.push_str(&format!("    {}: {},\n", py(k), py(v)));
        }
        out.push_str("}\n");
        args.push("headers=headers".into());
    }
    let b = req.body.as_ref();
    if let Some(j) = b.and_then(|b| b.json.as_ref()) {
        let pretty = serde_json::from_str::<serde_json::Value>(j)
            .map(|v| py_value(&v, 0))
            .unwrap_or_else(|_| py(j));
        out.push_str(&format!("payload = {pretty}\n"));
        args.push("json=payload".into());
    } else if let Some(f) = b.and_then(|b| b.form.as_ref()) {
        out.push_str("data = {\n");
        for (k, v) in f {
            out.push_str(&format!("    {}: {},\n", py(k), py(v)));
        }
        out.push_str("}\n");
        args.push("data=data".into());
    } else if let Some(t) = b.and_then(|b| b.text.as_ref()) {
        out.push_str(&format!("data = {}\n", py(t)));
        args.push("data=data".into());
    } else if let Some(f) = binary(req) {
        out.push_str(&format!("data = open({}, \"rb\")\n", py(f)));
        args.push("data=data".into());
    } else if let Some(mp) = multipart(req) {
        let (mut files, mut data) = (Vec::new(), Vec::new());
        for (k, p) in mp {
            match p {
                Part::Text(v) => data.push(format!("    {}: {},", py(k), py(v))),
                Part::File { file } => {
                    files.push(format!("    {}: open({}, \"rb\"),", py(k), py(file)))
                }
            }
        }
        if !data.is_empty() {
            out.push_str(&format!("data = {{\n{}\n}}\n", data.join("\n")));
            args.push("data=data".into());
        }
        if !files.is_empty() {
            out.push_str(&format!("files = {{\n{}\n}}\n", files.join("\n")));
            args.push("files=files".into());
        }
    }
    out.push_str(&format!(
        "\nres = requests.{m}({})\nprint(res.status_code, res.text)\n",
        args.join(", ")
    ));
    out
}

fn py_value(v: &serde_json::Value, depth: usize) -> String {
    use serde_json::Value as V;
    let pad = "    ".repeat(depth + 1);
    let end = "    ".repeat(depth);
    match v {
        V::Null => "None".into(),
        V::Bool(b) => if *b { "True" } else { "False" }.into(),
        V::Number(n) => n.to_string(),
        V::String(s) => py(s),
        V::Array(a) if a.is_empty() => "[]".into(),
        V::Array(a) => format!(
            "[\n{}\n{end}]",
            a.iter()
                .map(|x| format!("{pad}{},", py_value(x, depth + 1)))
                .collect::<Vec<_>>()
                .join("\n")
        ),
        V::Object(o) if o.is_empty() => "{}".into(),
        V::Object(o) => format!(
            "{{\n{}\n{end}}}",
            o.iter()
                .map(|(k, x)| format!("{pad}{}: {},", py(k), py_value(x, depth + 1)))
                .collect::<Vec<_>>()
                .join("\n")
        ),
    }
}

// ---------- Go ----------

fn go_str(s: &str) -> String {
    if !s.contains('`') && (s.contains('"') || s.contains('\\')) {
        format!("`{s}`")
    } else {
        serde_json::to_string(s).unwrap()
    }
}

fn go(req: &Request) -> String {
    let m = method(req);
    let mut imports = vec!["\"fmt\"", "\"io\"", "\"net/http\""];
    let mut pre = String::new();
    let body_expr = if let Some(mp) = multipart(req) {
        imports.extend(["\"bytes\"", "\"mime/multipart\"", "\"os\""]);
        pre.push_str("\tvar buf bytes.Buffer\n\tw := multipart.NewWriter(&buf)\n");
        for (k, p) in mp {
            match p {
                Part::Text(v) => pre.push_str(&format!("\tw.WriteField({}, {})\n", go_str(k), go_str(v))),
                Part::File { file } => pre.push_str(&format!(
                    "\tif f, err := os.ReadFile({}); err == nil {{\n\t\tfw, _ := w.CreateFormFile({}, {})\n\t\tfw.Write(f)\n\t}}\n",
                    go_str(file),
                    go_str(k),
                    go_str(file.rsplit(['/', '\\']).next().unwrap_or(file))
                )),
            }
        }
        pre.push_str("\tw.Close()\n\n");
        "&buf".to_string()
    } else if let Some(f) = binary(req) {
        imports.push("\"os\"");
        pre.push_str(&format!(
            "\tf, err := os.Open({})\n\tif err != nil {{\n\t\tpanic(err)\n\t}}\n\tdefer f.Close()\n\n",
            go_str(f)
        ));
        "f".to_string()
    } else if let Some((b, _)) = body_text(&req.body) {
        imports.push("\"strings\"");
        format!("strings.NewReader({})", go_str(&b))
    } else {
        "nil".to_string()
    };
    imports.sort();
    let mut out = format!(
        "package main\n\nimport (\n{}\n)\n\nfunc main() {{\n{pre}\treq, err := http.NewRequest({}, {}, {body_expr})\n\tif err != nil {{\n\t\tpanic(err)\n\t}}\n",
        imports
            .iter()
            .map(|i| format!("\t{i}"))
            .collect::<Vec<_>>()
            .join("\n"),
        go_str(&m),
        go_str(&req.url),
    );
    for (k, v) in headers_with_type(req) {
        if multipart(req).is_some() && k.eq_ignore_ascii_case("content-type") {
            continue;
        }
        out.push_str(&format!(
            "\treq.Header.Set({}, {})\n",
            go_str(&k),
            go_str(&v)
        ));
    }
    if multipart(req).is_some() {
        out.push_str("\treq.Header.Set(\"Content-Type\", w.FormDataContentType())\n");
    }
    out.push_str(
        "\n\tres, err := http.DefaultClient.Do(req)\n\tif err != nil {\n\t\tpanic(err)\n\t}\n\tdefer res.Body.Close()\n\tbody, _ := io.ReadAll(res.Body)\n\tfmt.Println(res.Status, string(body))\n}\n",
    );
    out
}

// ---------- Rust ----------

fn rs(s: &str) -> String {
    if s.contains('"') || s.contains('\\') {
        let mut hashes = String::from("#");
        while s.contains(&format!("\"{hashes}")) {
            hashes.push('#');
        }
        format!("r{hashes}\"{s}\"{hashes}")
    } else {
        format!("\"{s}\"")
    }
}

fn rust(req: &Request) -> String {
    let m = method(req);
    let method_call = match m.as_str() {
        "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" => {
            format!(".{}({})", m.to_lowercase(), rs(&req.url))
        }
        other => format!(
            ".request(reqwest::Method::from_bytes(b\"{other}\")?, {})",
            rs(&req.url)
        ),
    };
    let mut out = String::from(
        "// Cargo.toml: reqwest = { version = \"0.12\", features = [\"blocking\", \"multipart\"] }\n\nfn main() -> Result<(), Box<dyn std::error::Error>> {\n",
    );
    let mut chain = vec![format!(
        "    let res = reqwest::blocking::Client::new()\n        {method_call}"
    )];
    for (k, v) in headers_with_type(req) {
        if multipart(req).is_some() && k.eq_ignore_ascii_case("content-type") {
            continue;
        }
        chain.push(format!("        .header({}, {})", rs(&k), rs(&v)));
    }
    if let Some(mp) = multipart(req) {
        let mut f = String::from("    let form = reqwest::blocking::multipart::Form::new()");
        for (k, p) in mp {
            match p {
                Part::Text(v) => f.push_str(&format!("\n        .text({}, {})", rs(k), rs(v))),
                Part::File { file } => {
                    f.push_str(&format!("\n        .file({}, {})?", rs(k), rs(file)))
                }
            }
        }
        out.push_str(&f);
        out.push_str(";\n");
        chain.push("        .multipart(form)".into());
    } else if let Some(f) = binary(req) {
        chain.push(format!("        .body(std::fs::read({})?)", rs(f)));
    } else if let Some((b, _)) = body_text(&req.body) {
        chain.push(format!("        .body({})", rs(&b)));
    }
    chain.push("        .send()?;".into());
    out.push_str(&chain.join("\n"));
    out.push_str("\n    println!(\"{} {}\", res.status(), res.text()?);\n    Ok(())\n}\n");
    out
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use indexmap::IndexMap;

    fn post() -> Request {
        let mut headers = IndexMap::new();
        headers.insert("Authorization".into(), "Bearer abc".into());
        Request {
            name: "x".into(),
            method: "POST".into(),
            url: "https://api.x.com/users".into(),
            headers,
            body: Some(Body {
                json: Some("{\n  \"nome\": \"Ana d'Arc\",\n  \"ok\": true\n}".into()),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn curl_volta_igual() {
        let code = generate(&post(), "curl").unwrap();
        assert!(
            code.contains(r#"'{"nome":"Ana d'\''Arc","ok":true}'"#),
            "{code}"
        );
        // O curl gerado lido de volta dá a mesma requisição.
        let back = crate::curl::parse(&code).unwrap();
        assert_eq!(back.method, "POST");
        assert_eq!(back.url, "https://api.x.com/users");
        assert_eq!(back.headers["Authorization"], "Bearer abc");
        let j: serde_json::Value = serde_json::from_str(&back.body.unwrap().json.unwrap()).unwrap();
        assert_eq!(j["nome"], "Ana d'Arc");
    }

    #[test]
    fn binario_e_auth_assinada() {
        let req = Request {
            method: "PUT".into(),
            url: "https://b.s3.amazonaws.com/f.png".into(),
            body: Some(Body {
                binary: Some("/tmp/f.png".into()),
                ..Default::default()
            }),
            auth: Some(Auth::AwsV4 {
                access_key: "AK".into(),
                secret_key: "SK".into(),
                region: "us-east-1".into(),
                service: "s3".into(),
                session_token: String::new(),
            }),
            ..Default::default()
        };
        let c = generate(&req, "curl").unwrap();
        assert!(c.contains("--aws-sigv4 aws:amz:us-east-1:s3"), "{c}");
        assert!(c.contains("--user AK:SK"), "{c}");
        assert!(c.contains("--data-binary @/tmp/f.png"), "{c}");
        assert!(c.contains("Content-Type: image/png"), "{c}");
        let p = generate(&req, "python").unwrap();
        assert!(p.starts_with("# Auth AWS Signature V4"), "{p}");
        assert!(p.contains("data = open(\"/tmp/f.png\", \"rb\")"), "{p}");
        for lang in ["fetch", "go", "rust"] {
            assert!(generate(&req, lang).unwrap().contains("f.png"), "{lang}");
        }
        let d = Request {
            auth: Some(Auth::Digest {
                username: "ana".into(),
                password: "x".into(),
            }),
            ..Default::default()
        };
        let c = generate(&d, "curl").unwrap();
        assert!(c.contains("--digest") && c.contains("-u ana:x"), "{c}");
    }

    #[test]
    fn todas_as_linguagens() {
        for (lang, _) in LANGS {
            let code = generate(&post(), lang).unwrap();
            assert!(code.contains("https://api.x.com/users"), "{lang}: {code}");
            assert!(code.contains("Bearer abc"), "{lang}: {code}");
        }
        let py = generate(&post(), "python").unwrap();
        assert!(py.contains("\"ok\": True"), "{py}");
        assert!(py.contains("requests.post("), "{py}");
        let rs = generate(&post(), "rust").unwrap();
        assert!(rs.contains("r#\"{\"nome\""), "{rs}");
        assert!(generate(&post(), "cobol").is_err());
    }

    #[test]
    fn multipart_e_get() {
        let mut mp = IndexMap::new();
        mp.insert(
            "foto".into(),
            Part::File {
                file: "/tmp/a.png".into(),
            },
        );
        mp.insert("nome".into(), Part::Text("Ana".into()));
        let req = Request {
            method: "POST".into(),
            url: "http://x/up".into(),
            body: Some(Body {
                multipart: Some(mp),
                ..Default::default()
            }),
            ..Default::default()
        };
        let c = generate(&req, "curl").unwrap();
        assert!(
            c.contains("-F foto=@/tmp/a.png") && c.contains("-F nome=Ana"),
            "{c}"
        );
        let g = generate(
            &Request {
                url: "http://x".into(),
                ..Default::default()
            },
            "curl",
        )
        .unwrap();
        assert_eq!(g, "curl http://x");
    }
}
