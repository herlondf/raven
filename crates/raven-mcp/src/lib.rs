//! Servidor MCP do Raven (PROPOSTA.md, seção 7.1).
//!
//! Transporte Streamable HTTP, só com respostas JSON: `POST /mcp` recebe uma
//! mensagem JSON-RPC e devolve a resposta. Escuta só em `127.0.0.1`, exige
//! `Authorization: Bearer <token>` e recusa `Origin` que não seja local.
//!
//! Toda ferramenta passa pela [`Session`], que emite eventos; a tela mostra
//! o que a IA fez como se alguém tivesse clicado.

pub mod assistant;
pub mod tools;

use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use raven_core::Session;
use serde_json::{Value, json};
use tokio::sync::oneshot;

pub const SERVER_NAME: &str = "raven";
/// Versões do protocolo aceitas, da mais nova para a mais velha.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

#[derive(Clone)]
struct Ctx {
    session: Arc<Session>,
    token: Arc<str>,
}

/// Servidor rodando. Para quando é solto (drop) ou com [`McpServer::stop`].
pub struct McpServer {
    pub port: u16,
    pub token: String,
    shutdown: Option<oneshot::Sender<()>>,
}

impl McpServer {
    /// Sobe em `127.0.0.1:port` (`0` = porta livre).
    pub async fn start(session: Arc<Session>, port: u16, token: String) -> std::io::Result<Self> {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
        let port = listener.local_addr()?.port();
        let ctx = Ctx {
            session,
            token: token.clone().into(),
        };
        let app = Router::new()
            .route(
                "/mcp",
                post(handle_post)
                    .get(method_not_allowed)
                    .delete(end_session),
            )
            .with_state(ctx);
        let (tx, rx) = oneshot::channel::<()>();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = rx.await;
                })
                .await;
        });
        Ok(Self {
            port,
            token,
            shutdown: Some(tx),
        })
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/mcp", self.port)
    }

    pub fn stop(mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

/// Token aleatório de 32 bytes em hexadecimal.
pub fn new_token() -> String {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).expect("fonte de aleatoriedade do sistema");
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

fn authorized(ctx: &Ctx, headers: &HeaderMap) -> bool {
    let Some(value) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let Some(given) = value.strip_prefix("Bearer ") else {
        return false;
    };
    // Comparação em tempo constante.
    let a = given.as_bytes();
    let b = ctx.token.as_bytes();
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Contra DNS rebinding: navegador mandando de outro site é recusado.
fn origin_ok(headers: &HeaderMap) -> bool {
    match headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        None => true,
        Some(o) => {
            let host = o.split("://").nth(1).unwrap_or(o);
            let host = host.split(['/', ':']).next().unwrap_or("");
            matches!(host, "127.0.0.1" | "localhost" | "[::1]") || o == "null"
        }
    }
}

async fn method_not_allowed() -> impl IntoResponse {
    (StatusCode::METHOD_NOT_ALLOWED, "use POST")
}

async fn end_session() -> impl IntoResponse {
    StatusCode::OK
}

async fn handle_post(State(ctx): State<Ctx>, headers: HeaderMap, body: String) -> Response {
    if !origin_ok(&headers) {
        return (StatusCode::FORBIDDEN, "origem não permitida").into_response();
    }
    if !authorized(&ctx, &headers) {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer")],
            "token ausente ou inválido",
        )
            .into_response();
    }
    let msg: Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            return axum::Json(rpc_error(
                Value::Null,
                -32700,
                &format!("JSON inválido: {e}"),
            ))
            .into_response();
        }
    };
    let reply = match msg {
        Value::Array(batch) => {
            let mut out = Vec::new();
            for m in batch {
                if let Some(r) = handle_message(&ctx, m).await {
                    out.push(r);
                }
            }
            if out.is_empty() {
                None
            } else {
                Some(Value::Array(out))
            }
        }
        m => handle_message(&ctx, m).await,
    };
    match reply {
        Some(r) => axum::Json(r).into_response(),
        // Notificação ou resposta do cliente: nada a devolver.
        None => StatusCode::ACCEPTED.into_response(),
    }
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn rpc_ok(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

async fn handle_message(ctx: &Ctx, msg: Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str);
    let (Some(id), Some(method)) = (id, method) else {
        return None;
    };
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let reply = match method {
        "initialize" => {
            let asked = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("");
            let version = PROTOCOL_VERSIONS
                .iter()
                .find(|v| **v == asked)
                .unwrap_or(&PROTOCOL_VERSIONS[0]);
            rpc_ok(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": {
                        "name": SERVER_NAME,
                        "title": "Raven",
                        "version": env!("CARGO_PKG_VERSION"),
                    },
                    "instructions": tools::INSTRUCTIONS,
                }),
            )
        }
        "ping" => rpc_ok(id, json!({})),
        "tools/list" => rpc_ok(id, json!({ "tools": tools::list() })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match tools::call(&ctx.session, name, args).await {
                Ok(v) => rpc_ok(id, tool_result(v, false)),
                Err(tools::CallError::Unknown) => {
                    rpc_error(id, -32602, &format!("ferramenta desconhecida: {name}"))
                }
                Err(tools::CallError::Failed(msg)) => {
                    rpc_ok(id, tool_result(json!({ "erro": msg }), true))
                }
            }
        }
        "resources/list" => rpc_ok(id, json!({ "resources": [] })),
        "resources/templates/list" => rpc_ok(id, json!({ "resourceTemplates": [] })),
        "prompts/list" => rpc_ok(id, json!({ "prompts": [] })),
        other => rpc_error(id, -32601, &format!("método não suportado: {other}")),
    };
    Some(reply)
}

fn tool_result(v: Value, is_error: bool) -> Value {
    let text = serde_json::to_string_pretty(&v).unwrap_or_default();
    let mut out = json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error,
    });
    if v.is_object() {
        out["structuredContent"] = v;
    }
    out
}
