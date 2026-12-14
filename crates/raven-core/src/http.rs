//! Disparo de requisições HTTP.

use std::collections::HashMap;
use std::time::Instant;

use reqwest::Method;
use reqwest::header::{CONTENT_TYPE, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};

use crate::{Body, Error, Part, Request, resolve_vars};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Response {
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<Header>,
    pub body: String,
    /// Tamanho do corpo em bytes, como veio do servidor (já descompactado).
    pub size: usize,
    /// Do disparo até o corpo inteiro chegar.
    pub elapsed_ms: u64,
    /// Corpo em base64 quando não é texto (imagem, PDF, zip...), para a tela
    /// mostrar a prévia e salvar o arquivo como veio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_base64: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Header {
    pub name: String,
    pub value: String,
}

async fn apply_body(
    builder: reqwest::RequestBuilder,
    body: &Body,
    has_content_type: bool,
    vars: &HashMap<String, String>,
) -> Result<reqwest::RequestBuilder, Error> {
    let with_type = |b: reqwest::RequestBuilder, t: &str| {
        if has_content_type {
            b
        } else {
            b.header(CONTENT_TYPE, t)
        }
    };
    if let Some(json) = &body.json {
        return Ok(with_type(builder, "application/json").body(resolve_vars(json, vars)));
    }
    if let Some(text) = &body.text {
        return Ok(with_type(builder, "text/plain; charset=utf-8").body(resolve_vars(text, vars)));
    }
    if let Some(form) = &body.form {
        let pairs: Vec<(String, String)> = form
            .iter()
            .map(|(k, v)| (resolve_vars(k, vars), resolve_vars(v, vars)))
            .collect();
        let encoded = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(&pairs)
            .finish();
        return Ok(with_type(builder, "application/x-www-form-urlencoded").body(encoded));
    }
    if let Some(parts) = &body.multipart {
        let mut form = reqwest::multipart::Form::new();
        for (name, part) in parts {
            let name = resolve_vars(name, vars);
            form = match part {
                Part::Text(v) => form.text(name, resolve_vars(v, vars)),
                Part::File { file } => {
                    let path = std::path::PathBuf::from(resolve_vars(file, vars));
                    let bytes = tokio::fs::read(&path)
                        .await
                        .map_err(|e| Error::io(&path, e))?;
                    let file_name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    form.part(
                        name,
                        reqwest::multipart::Part::bytes(bytes).file_name(file_name),
                    )
                }
            };
        }
        return Ok(builder.multipart(form));
    }
    Ok(builder)
}

/// User-Agent que o Raven manda quando a requisição não diz outro.
pub const USER_AGENT: &str = concat!("Raven/", env!("CARGO_PKG_VERSION"));

/// Headers que o Raven põe sozinho e que dá para desligar por requisição (como o
/// Postman): nome, valor. Host, Content-Length, Accept e Content-Type também vão,
/// mas não se desligam. Um header com o mesmo nome na requisição substitui o automático.
pub const AUTO_HEADERS: &[(&str, &str)] = &[
    ("user-agent", USER_AGENT),
    ("accept-encoding", "gzip, deflate, br"),
    ("connection", "keep-alive"),
];

/// Cliente padrão do Raven. Crie um só e reaproveite (mantém conexões abertas).
/// Descomprime gzip, deflate e brotli (e por isso manda Accept-Encoding).
pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .gzip(true)
        .brotli(true)
        .deflate(true)
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .expect("configuração fixa do cliente HTTP")
}

/// Troca as variáveis e dispara a requisição.
pub async fn send(
    client: &reqwest::Client,
    req: &Request,
    vars: &HashMap<String, String>,
) -> Result<Response, Error> {
    let method_name = req.method.trim().to_uppercase();
    let method = Method::from_bytes(method_name.as_bytes())
        .map_err(|_| Error::InvalidMethod(req.method.clone()))?;

    let url_text = resolve_vars(req.url.trim(), vars);
    let url = reqwest::Url::parse(&url_text).map_err(|e| Error::InvalidUrl {
        url: url_text.clone(),
        reason: e.to_string(),
    })?;

    let mut builder = client.request(method, url);
    let mut has_content_type = false;
    for (name, value) in &req.headers {
        let name = resolve_vars(name.trim(), vars);
        if name.is_empty() {
            continue;
        }
        let value = resolve_vars(value, vars);
        let header_name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| Error::InvalidHeader(name.clone()))?;
        let header_value =
            HeaderValue::from_str(&value).map_err(|_| Error::InvalidHeader(name.clone()))?;
        has_content_type |= header_name == CONTENT_TYPE;
        builder = builder.header(header_name, header_value);
    }
    // Os automáticos que a requisição não trouxe nem desligou. Accept-Encoding
    // desligado vira "identity" (sem isso o cliente pediria compressão sozinho).
    for (name, value) in AUTO_HEADERS {
        if req
            .headers
            .keys()
            .any(|k| k.trim().eq_ignore_ascii_case(name))
        {
            continue;
        }
        let off = req
            .options
            .off_headers
            .iter()
            .any(|o| o.eq_ignore_ascii_case(name));
        match (off, *name) {
            (true, "accept-encoding") => builder = builder.header(*name, "identity"),
            (true, _) => {}
            (false, _) => builder = builder.header(*name, *value),
        }
    }

    if let Some(body) = &req.body {
        builder = apply_body(builder, body, has_content_type, vars).await?;
    }

    let start = Instant::now();
    let res = builder.send().await?;
    let status = res.status();
    let headers = res
        .headers()
        .iter()
        .map(|(name, value)| Header {
            name: name.to_string(),
            value: String::from_utf8_lossy(value.as_bytes()).into_owned(),
        })
        .collect();
    let bytes = res.bytes().await?;
    let elapsed_ms = start.elapsed().as_millis() as u64;

    Ok(Response {
        status: status.as_u16(),
        status_text: status.canonical_reason().unwrap_or("").into(),
        headers,
        body: String::from_utf8_lossy(&bytes).into_owned(),
        size: bytes.len(),
        elapsed_ms,
        body_base64: std::str::from_utf8(&bytes).is_err().then(|| base64(&bytes)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// Servidor de uma conexão só. Responde com o que recebeu:
    /// `MÉTODO PATH\ncontent-type: ...\n\nCORPO`.
    async fn eco() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            let head_end = loop {
                let n = sock.read(&mut chunk).await.unwrap();
                buf.extend_from_slice(&chunk[..n]);
                if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break i + 4;
                }
            };
            let head = String::from_utf8_lossy(&buf[..head_end]).to_lowercase();
            let len: usize = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .map(|v| v.trim().parse().unwrap())
                .unwrap_or(0);
            while buf.len() < head_end + len {
                let n = sock.read(&mut chunk).await.unwrap();
                buf.extend_from_slice(&chunk[..n]);
            }
            let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
            let first = head.lines().next().unwrap();
            let line = first.rsplit_once(' ').unwrap().0;
            let ctype = head
                .lines()
                .find(|l| l.to_lowercase().starts_with("content-type:"))
                .unwrap_or("content-type: -")
                .to_lowercase();
            let body = String::from_utf8_lossy(&buf[head_end..]);
            let out = format!("{line}\n{ctype}\n\n{body}");
            let res = format!(
                "HTTP/1.1 201 Created\r\nX-Raven: sim\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}",
                out.len()
            );
            sock.write_all(res.as_bytes()).await.unwrap();
        });
        format!("http://{addr}")
    }

    fn vars(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[tokio::test]
    async fn get_simples() {
        let base = eco().await;
        let req = Request {
            url: format!("{base}/users?page=2"),
            ..Default::default()
        };
        let res = send(&client(), &req, &vars(&[])).await.unwrap();
        assert_eq!(res.status, 201);
        assert_eq!(res.status_text, "Created");
        assert!(res.body.starts_with("GET /users?page=2\n"), "{}", res.body);
        assert!(
            res.headers
                .iter()
                .any(|h| h.name == "x-raven" && h.value == "sim")
        );
        assert_eq!(res.size, res.body.len());
    }

    #[tokio::test]
    async fn post_json_com_variaveis() {
        let base = eco().await;
        let mut req = Request {
            method: "post".into(),
            url: "{{base_url}}/users".into(),
            body: Some(Body {
                json: Some(r#"{"name":"{{nome}}"}"#.into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        req.headers.insert("X-Token".into(), "{{token}}".into());
        let v = vars(&[("base_url", &base), ("nome", "Ana"), ("token", "abc")]);
        let res = send(&client(), &req, &v).await.unwrap();
        assert_eq!(
            res.body,
            "POST /users\ncontent-type: application/json\n\n{\"name\":\"Ana\"}"
        );
    }

    #[tokio::test]
    async fn content_type_do_usuario_prevalece() {
        let base = eco().await;
        let mut req = Request {
            method: "PUT".into(),
            url: base,
            body: Some(Body {
                text: Some("oi".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        req.headers.insert("Content-Type".into(), "text/csv".into());
        let res = send(&client(), &req, &vars(&[])).await.unwrap();
        assert!(
            res.body.contains("content-type: text/csv\n"),
            "{}",
            res.body
        );
        assert!(res.body.ends_with("\n\noi"));
    }

    #[tokio::test]
    async fn erros_de_montagem() {
        let c = client();
        let bad = |method: &str, url: &str| Request {
            method: method.into(),
            url: url.into(),
            ..Default::default()
        };
        let none = vars(&[]);
        assert!(matches!(
            send(&c, &bad("GE T", "http://x"), &none).await,
            Err(Error::InvalidMethod(_))
        ));
        assert!(matches!(
            send(&c, &bad("GET", "{{base_url}}/x"), &none).await,
            Err(Error::InvalidUrl { .. })
        ));
        let mut req = bad("GET", "http://x");
        req.headers.insert("Nome Ruim".into(), "v".into());
        assert!(matches!(
            send(&c, &req, &none).await,
            Err(Error::InvalidHeader(_))
        ));
    }

    #[tokio::test]
    async fn corpo_form_urlencoded() {
        let base = eco().await;
        let mut form = indexmap::IndexMap::new();
        form.insert("nome".to_string(), "{{n}}".to_string());
        form.insert("cidade".to_string(), "São Paulo".to_string());
        let req = Request {
            method: "POST".into(),
            url: base,
            body: Some(Body {
                form: Some(form),
                ..Default::default()
            }),
            ..Default::default()
        };
        let res = send(&client(), &req, &vars(&[("n", "Ana Maria")]))
            .await
            .unwrap();
        assert!(
            res.body
                .ends_with("content-type: application/x-www-form-urlencoded\n\nnome=Ana+Maria&cidade=S%C3%A3o+Paulo"),
            "{}",
            res.body
        );
    }

    #[tokio::test]
    async fn corpo_multipart_com_arquivo() {
        let base = eco().await;
        let dir = crate::testutil::tempdir("multipart");
        let f = dir.join("a.txt");
        std::fs::write(&f, "conteudo-do-arquivo").unwrap();
        let mut parts = indexmap::IndexMap::new();
        parts.insert("campo".to_string(), Part::Text("valor".into()));
        parts.insert(
            "doc".to_string(),
            Part::File {
                file: f.display().to_string(),
            },
        );
        let req = Request {
            method: "POST".into(),
            url: base,
            body: Some(Body {
                multipart: Some(parts),
                ..Default::default()
            }),
            ..Default::default()
        };
        let res = send(&client(), &req, &vars(&[])).await.unwrap();
        assert!(
            res.body
                .contains("content-type: multipart/form-data; boundary="),
            "{}",
            res.body
        );
        assert!(res.body.contains("name=\"campo\"\r\n\r\nvalor"));
        assert!(res.body.contains("filename=\"a.txt\""));
        assert!(res.body.contains("conteudo-do-arquivo"));
    }

    /// Usa a rede de verdade. Rodar com `cargo test -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn https_real() {
        let req = Request {
            url: "https://example.com".into(),
            ..Default::default()
        };
        let res = send(&client(), &req, &vars(&[])).await.unwrap();
        assert_eq!(res.status, 200);
    }

    /// Servidor de uma conexão que devolve, no corpo, os headers que recebeu.
    async fn cabecalhos() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = sock.read(&mut chunk).await.unwrap();
                buf.extend_from_slice(&chunk[..n]);
            }
            let head = String::from_utf8_lossy(&buf).to_lowercase();
            let res = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{head}",
                head.len()
            );
            sock.write_all(res.as_bytes()).await.unwrap();
        });
        format!("http://{addr}/")
    }

    #[tokio::test]
    async fn headers_automaticos_e_desligados() {
        let mut req = Request {
            method: "GET".into(),
            url: cabecalhos().await,
            ..Default::default()
        };
        let head = send(&client(), &req, &vars(&[])).await.unwrap().body;
        assert!(
            head.contains(&format!("user-agent: {}", USER_AGENT.to_lowercase())),
            "{head}"
        );
        assert!(
            head.contains("accept-encoding: gzip, deflate, br"),
            "{head}"
        );
        assert!(head.contains("connection: keep-alive"), "{head}");
        req.url = cabecalhos().await;
        req.options.off_headers = vec!["user-agent".into(), "accept-encoding".into()];
        req.headers.insert("Connection".into(), "close".into());
        let head = send(&client(), &req, &vars(&[])).await.unwrap().body;
        assert!(!head.contains("user-agent:"), "{head}");
        assert!(head.contains("accept-encoding: identity"), "{head}");
        assert!(
            head.contains("connection: close") && !head.contains("keep-alive"),
            "{head}"
        );
    }
}

/// Base64 padrão (RFC 4648), sem depender de crate.
pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod base64_tests {
    #[test]
    fn codifica() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foo"), "Zm9v");
        assert_eq!(super::base64(&[0xff, 0xfe, 0x00, 0x10]), "//4AEA==");
    }
}
