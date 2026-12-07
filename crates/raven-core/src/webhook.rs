//! Receptor de webhooks: aceita qualquer chamada e mostra o que chegou (fase 7).

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, Uri};
use serde::{Deserialize, Serialize};

use crate::session::{Event, Session};

/// Quantos eventos ficam guardados.
pub const KEEP: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WebhookConfig {
    pub port: u16,
}

#[derive(Debug, Clone, Serialize)]
pub struct WebhookStatus {
    pub running: bool,
    pub port: Option<u16>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WebhookEvent {
    pub id: u64,
    pub ts: i64,
    pub method: String,
    pub path: String,
    pub query: Option<String>,
    pub headers: Vec<crate::http::Header>,
    pub body: String,
    pub size: usize,
}

pub(crate) async fn handle(
    State(session): State<Arc<Session>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> axum::Json<serde_json::Value> {
    let event = {
        let mut servers = session.servers.lock().unwrap();
        servers.webhook_seq += 1;
        let event = WebhookEvent {
            id: servers.webhook_seq,
            ts: crate::servers::now_ms(),
            method: method.to_string(),
            path: uri.path().to_string(),
            query: uri.query().map(String::from),
            headers: headers
                .iter()
                .map(|(k, v)| crate::http::Header {
                    name: k.to_string(),
                    value: String::from_utf8_lossy(v.as_bytes()).into_owned(),
                })
                .collect(),
            body: String::from_utf8_lossy(&body).into_owned(),
            size: body.len(),
        };
        servers.webhook_events.push_front(event.clone());
        servers.webhook_events.truncate(KEEP);
        event
    };
    let id = event.id;
    session.emit(Event::WebhookReceived { event });
    axum::Json(serde_json::json!({ "ok": true, "id": id }))
}
