//! Ajudas para os testes.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

static N: AtomicU32 = AtomicU32::new(0);

/// Pasta temporária nova e vazia.
pub fn tempdir(tag: &str) -> PathBuf {
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("raven-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Servidor HTTP de teste. Responde JSON com o que recebeu:
/// `{"method", "path", "headers": {minúsculo: valor}, "body"}`.
/// `/status/NNN` responde com esse status; `/set-cookie/a=1` manda o cookie;
/// `/redirect` redireciona (302) para `/eco`. `/token` faz papel de servidor OAuth 2:
/// devolve um `access_token` novo a cada chamada e o corpo que recebeu.
pub async fn echo_server() -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 8192];
                let head_end = loop {
                    let n = sock.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break i + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
                let mut lines = head.lines();
                let mut first = lines.next().unwrap().split(' ');
                let method = first.next().unwrap().to_string();
                let path = first.next().unwrap().to_string();
                let mut headers = serde_json::Map::new();
                for l in lines {
                    if let Some((k, v)) = l.split_once(':') {
                        headers.insert(k.trim().to_lowercase(), v.trim().into());
                    }
                }
                let len: usize = headers
                    .get("content-length")
                    .and_then(|v| v.as_str()?.parse().ok())
                    .unwrap_or(0);
                while buf.len() < head_end + len {
                    let n = sock.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                let body = String::from_utf8_lossy(&buf[head_end..]).into_owned();
                let status: u16 = path
                    .strip_prefix("/status/")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(200);
                let out = if path.starts_with("/token") {
                    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    serde_json::json!({"access_token": format!("tk-{n}"), "expires_in": 3600, "got": body})
                } else if path == "/graphql" && body.contains("__schema") {
                    // Introspecção mínima.
                    serde_json::json!({"data": {"__schema": {"queryType": {"name": "Query"}, "types": [
                        {"kind": "OBJECT", "name": "Query", "interfaces": [], "fields": [
                            {"name": "ping", "args": [], "type": {"kind": "SCALAR", "name": "String"}}
                        ]}
                    ]}}})
                } else {
                    serde_json::json!({"method": method, "path": path, "headers": headers, "body": body})
                }
                .to_string();
                // /set-cookie/a=1 manda Set-Cookie; /redirect manda para /eco.
                let mut extra = String::new();
                let mut status = status;
                if let Some(c) = path.strip_prefix("/set-cookie/") {
                    extra = format!("Set-Cookie: {c}; Path=/\r\n");
                } else if path == "/redirect" {
                    status = 302;
                    extra = "Location: /eco\r\n".into();
                }
                // /sse: dois eventos e fecha.
                let (ctype, out) = if path == "/sse" {
                    (
                        "text/event-stream",
                        format!(
                            "event: oi\ndata: {}\n\n: ping\ndata: dois\n\n",
                            headers["authorization"].as_str().unwrap_or("-")
                        ),
                    )
                } else {
                    ("application/json", out)
                };
                let res = format!(
                    "HTTP/1.1 {status} X\r\n{extra}Content-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}",
                    out.len()
                );
                let _ = sock.write_all(res.as_bytes()).await;
            });
        }
    });
    format!("http://{addr}")
}

/// Servidor WebSocket que devolve cada texto com "eco: " na frente.
pub async fn ws_echo_server() -> String {
    use futures_util::{SinkExt, StreamExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((sock, _)) = l.accept().await {
            tokio::spawn(async move {
                let Ok(mut ws) = tokio_tungstenite::accept_async(sock).await else {
                    return;
                };
                let _ = ws
                    .send(tokio_tungstenite::tungstenite::Message::text("bem-vindo"))
                    .await;
                while let Some(Ok(m)) = ws.next().await {
                    if let tokio_tungstenite::tungstenite::Message::Text(t) = m {
                        let _ = ws
                            .send(tokio_tungstenite::tungstenite::Message::text(format!(
                                "eco: {t}"
                            )))
                            .await;
                    }
                }
            });
        }
    });
    format!("ws://{addr}")
}
