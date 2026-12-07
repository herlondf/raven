//! Disparo de requisições HTTP.

use std::collections::HashMap;
use std::time::Instant;

use reqwest::Method;
use reqwest::header::{CONTENT_TYPE, HeaderName, HeaderValue};
use serde::Serialize;

use crate::{Error, Request, resolve_vars};

#[derive(Debug, Clone, Serialize)]
pub struct Response {
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<Header>,
    pub body: String,
    /// Tamanho do corpo em bytes, como veio do servidor (já descompactado).
    pub size: usize,
    /// Do disparo até o corpo inteiro chegar.
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Header {
    pub name: String,
    pub value: String,
}

/// Cliente padrão do Raven. Crie um só e reaproveite (mantém conexões abertas).
pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("Raven/", env!("CARGO_PKG_VERSION")))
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

    if let Some(body) = &req.body {
        if let Some(json) = &body.json {
            if !has_content_type {
                builder = builder.header(CONTENT_TYPE, "application/json");
            }
            builder = builder.body(resolve_vars(json, vars));
        } else if let Some(text) = &body.text {
            if !has_content_type {
                builder = builder.header(CONTENT_TYPE, "text/plain; charset=utf-8");
            }
            builder = builder.body(resolve_vars(text, vars));
        }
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Body;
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
                text: None,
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
                json: None,
                text: Some("oi".into()),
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
}
