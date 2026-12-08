//! Conexões que ficam abertas: WebSocket (manda e recebe) e Server-Sent
//! Events (só recebe). Cada conexão guarda as mensagens numa linha do tempo
//! e avisa a tela a cada uma.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tokio::sync::mpsc;

use crate::Error;

/// Quantas mensagens cada conexão guarda (as mais antigas saem).
const KEEP: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Ws,
    Sse,
}

impl Kind {
    /// WS pelo método ("WS") ou pelo esquema (ws://, wss://); SSE pelo método.
    pub fn of(method: &str, url: &str) -> Option<Kind> {
        let u = url.trim_start().to_ascii_lowercase();
        match method.to_ascii_uppercase().as_str() {
            "WS" => Some(Kind::Ws),
            "SSE" => Some(Kind::Sse),
            _ if u.starts_with("ws://") || u.starts_with("wss://") => Some(Kind::Ws),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    /// Chegou do servidor.
    In,
    /// Mandamos.
    Out,
    /// Conectou, fechou, erro.
    Info,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct Message {
    pub seq: u64,
    pub dir: Dir,
    pub data: String,
    /// SSE: o `event:` (ausente = "message").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<String>,
    /// Milissegundos desde 1970.
    pub ts: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Info {
    /// Caminho da requisição, ou "avulsa:N".
    pub id: String,
    pub kind: Kind,
    pub url: String,
    pub open: bool,
    pub opened_at: u64,
    pub messages: usize,
}

pub(crate) type Emit = Arc<dyn Fn(StreamEvent) + Send + Sync>;

/// O que a conexão avisa (a sessão transforma em `Event`).
pub(crate) enum StreamEvent {
    Message { id: String, message: Message },
    State { info: Info },
}

struct Conn {
    kind: Kind,
    url: String,
    open: Arc<Mutex<bool>>,
    opened_at: u64,
    log: Arc<Mutex<Vec<Message>>>,
    /// Só WebSocket.
    tx: Option<mpsc::UnboundedSender<String>>,
    task: tokio::task::JoinHandle<()>,
}

impl Conn {
    fn info(&self, id: &str) -> Info {
        Info {
            id: id.into(),
            kind: self.kind,
            url: self.url.clone(),
            open: *self.open.lock().unwrap(),
            opened_at: self.opened_at,
            messages: self.log.lock().unwrap().len(),
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Anota uma mensagem na linha do tempo e avisa.
#[derive(Clone)]
struct Logger {
    id: String,
    log: Arc<Mutex<Vec<Message>>>,
    emit: Emit,
}

impl Logger {
    fn push(&self, dir: Dir, data: impl Into<String>, event: Option<String>) {
        let message = {
            let mut log = self.log.lock().unwrap();
            let seq = log.last().map(|m| m.seq + 1).unwrap_or(1);
            let m = Message {
                seq,
                dir,
                data: data.into(),
                event,
                ts: now_ms(),
            };
            log.push(m.clone());
            if log.len() > KEEP {
                let extra = log.len() - KEEP;
                log.drain(..extra);
            }
            m
        };
        (self.emit)(StreamEvent::Message {
            id: self.id.clone(),
            message,
        });
    }
}

#[derive(Default)]
pub(crate) struct Streams {
    conns: Mutex<HashMap<String, Conn>>,
    next: Mutex<u64>,
}

impl Streams {
    /// Id para uma conexão sem requisição salva.
    pub fn scratch_id(&self) -> String {
        let mut n = self.next.lock().unwrap();
        *n += 1;
        format!("avulsa:{n}")
    }

    pub fn list(&self) -> Vec<Info> {
        let mut v: Vec<Info> = self
            .conns
            .lock()
            .unwrap()
            .iter()
            .map(|(id, c)| c.info(id))
            .collect();
        v.sort_by_key(|i| i.opened_at);
        v
    }

    pub fn info(&self, id: &str) -> Option<Info> {
        self.conns.lock().unwrap().get(id).map(|c| c.info(id))
    }

    /// Mensagens depois de `after` (0 = todas).
    pub fn messages(&self, id: &str, after: u64) -> Result<Vec<Message>, Error> {
        let conns = self.conns.lock().unwrap();
        let c = conns
            .get(id)
            .ok_or_else(|| Error::NotFound(format!("conexão {id}")))?;
        Ok(c.log
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.seq > after)
            .cloned()
            .collect())
    }

    pub fn send(&self, id: &str, text: &str) -> Result<(), Error> {
        let conns = self.conns.lock().unwrap();
        let c = conns
            .get(id)
            .ok_or_else(|| Error::NotFound(format!("conexão {id}")))?;
        let tx =
            c.tx.as_ref()
                .ok_or_else(|| Error::Other("SSE só recebe; para mandar, use WebSocket".into()))?;
        if !*c.open.lock().unwrap() {
            return Err(Error::Other("a conexão está fechada".into()));
        }
        tx.send(text.to_string())
            .map_err(|_| Error::Other("a conexão está fechada".into()))
    }

    /// Fecha e esquece a conexão (a linha do tempo vai junto).
    pub fn close(&self, id: &str, emit: &Emit) -> bool {
        let Some(c) = self.conns.lock().unwrap().remove(id) else {
            return false;
        };
        c.task.abort();
        *c.open.lock().unwrap() = false;
        emit(StreamEvent::State { info: c.info(id) });
        true
    }

    pub fn close_all(&self, emit: &Emit) {
        let ids: Vec<String> = self.conns.lock().unwrap().keys().cloned().collect();
        for id in ids {
            self.close(&id, emit);
        }
    }

    /// Abre (fecha antes a que tiver o mesmo id). `req` já vem com variáveis
    /// e auth resolvidas.
    pub fn open(
        &self,
        id: String,
        kind: Kind,
        req: &crate::Request,
        client: reqwest::Client,
        emit: Emit,
    ) -> Info {
        self.close(&id, &emit);
        let log = Arc::new(Mutex::new(Vec::new()));
        let open = Arc::new(Mutex::new(false));
        let logger = Logger {
            id: id.clone(),
            log: log.clone(),
            emit: emit.clone(),
        };
        let state = {
            let (id, emit, open, log) = (id.clone(), emit.clone(), open.clone(), log.clone());
            let url = req.url.clone();
            let opened_at = now_ms();
            move |is_open: bool| {
                *open.lock().unwrap() = is_open;
                emit(StreamEvent::State {
                    info: Info {
                        id: id.clone(),
                        kind,
                        url: url.clone(),
                        open: is_open,
                        opened_at,
                        messages: log.lock().unwrap().len(),
                    },
                });
            }
        };
        let (tx, task) = match kind {
            Kind::Ws => {
                let (tx, rx) = mpsc::unbounded_channel();
                let task = tokio::spawn(run_ws(req.clone(), rx, logger, state));
                (Some(tx), task)
            }
            Kind::Sse => {
                let task = tokio::spawn(run_sse(req.clone(), client, logger, state));
                (None, task)
            }
        };
        let conn = Conn {
            kind,
            url: req.url.clone(),
            open,
            opened_at: now_ms(),
            log,
            tx,
            task,
        };
        let info = conn.info(&id);
        self.conns.lock().unwrap().insert(id, conn);
        info
    }
}

async fn run_ws(
    req: crate::Request,
    mut rx: mpsc::UnboundedReceiver<String>,
    log: Logger,
    state: impl Fn(bool),
) {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::{Message as WsMsg, client::IntoClientRequest};

    let mut request = match req.url.as_str().into_client_request() {
        Ok(r) => r,
        Err(e) => {
            log.push(Dir::Error, format!("URL inválida: {e}"), None);
            return;
        }
    };
    for (k, v) in &req.headers {
        if let (Ok(k), Ok(v)) = (
            reqwest::header::HeaderName::from_bytes(k.as_bytes()),
            reqwest::header::HeaderValue::from_str(v),
        ) {
            request.headers_mut().insert(k, v);
        }
    }
    log.push(Dir::Info, format!("Conectando a {}", req.url), None);
    let (socket, res) = match tokio_tungstenite::connect_async(request).await {
        Ok(s) => s,
        Err(e) => {
            log.push(Dir::Error, format!("Não conectou: {e}"), None);
            state(false);
            return;
        }
    };
    log.push(
        Dir::Info,
        format!("Conectado ({})", res.status().as_u16()),
        None,
    );
    state(true);
    let (mut sink, mut stream) = socket.split();
    loop {
        tokio::select! {
            out = rx.recv() => {
                let Some(text) = out else { break };
                match sink.send(WsMsg::text(text.clone())).await {
                    Ok(()) => log.push(Dir::Out, text, None),
                    Err(e) => {
                        log.push(Dir::Error, format!("Não mandou: {e}"), None);
                        break;
                    }
                }
            }
            msg = stream.next() => match msg {
                Some(Ok(WsMsg::Text(t))) => log.push(Dir::In, t.to_string(), None),
                Some(Ok(WsMsg::Binary(b))) => {
                    log.push(Dir::In, format!("[binário, {} bytes] {}", b.len(), crate::http::base64(&b)), None)
                }
                Some(Ok(WsMsg::Close(frame))) => {
                    let why = frame
                        .map(|f| format!(" ({} {})", u16::from(f.code), f.reason))
                        .unwrap_or_default();
                    log.push(Dir::Info, format!("O servidor fechou{why}"), None);
                    break;
                }
                Some(Ok(_)) => {} // ping/pong: a biblioteca responde
                Some(Err(e)) => {
                    log.push(Dir::Error, format!("Erro: {e}"), None);
                    break;
                }
                None => {
                    log.push(Dir::Info, "Conexão encerrada", None);
                    break;
                }
            }
        }
    }
    state(false);
}

async fn run_sse(req: crate::Request, client: reqwest::Client, log: Logger, state: impl Fn(bool)) {
    let mut b = client.get(&req.url);
    let mut has_accept = false;
    for (k, v) in &req.headers {
        has_accept |= k.eq_ignore_ascii_case("accept");
        b = b.header(k, v);
    }
    if !has_accept {
        b = b.header("Accept", "text/event-stream");
    }
    // Conexão longa: sem o timeout de requisição comum.
    b = b.timeout(std::time::Duration::from_secs(60 * 60 * 24));
    log.push(Dir::Info, format!("Conectando a {}", req.url), None);
    let mut res = match b.send().await {
        Ok(r) => r,
        Err(e) => {
            log.push(Dir::Error, format!("Não conectou: {e}"), None);
            state(false);
            return;
        }
    };
    let status = res.status();
    let ctype = res
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if !status.is_success() {
        let body = res.text().await.unwrap_or_default();
        log.push(Dir::Error, format!("Status {status}: {body}"), None);
        state(false);
        return;
    }
    let warn = if ctype.contains("event-stream") {
        String::new()
    } else {
        format!(" · atenção: Content-Type é {ctype:?}")
    };
    log.push(
        Dir::Info,
        format!("Conectado ({}){warn}", status.as_u16()),
        None,
    );
    state(true);
    let mut parser = SseParser::default();
    loop {
        match res.chunk().await {
            Ok(Some(bytes)) => {
                for ev in parser.feed(&String::from_utf8_lossy(&bytes)) {
                    log.push(Dir::In, ev.data, ev.event);
                }
            }
            Ok(None) => {
                log.push(Dir::Info, "O servidor encerrou o fluxo", None);
                break;
            }
            Err(e) => {
                log.push(Dir::Error, format!("Erro: {e}"), None);
                break;
            }
        }
    }
    state(false);
}

#[derive(Debug, PartialEq)]
pub(crate) struct SseEvent {
    pub event: Option<String>,
    pub data: String,
}

/// Lê o formato text/event-stream aos pedaços (um evento pode vir partido).
#[derive(Default)]
pub(crate) struct SseParser {
    buf: String,
    event: Option<String>,
    data: Vec<String>,
}

impl SseParser {
    pub fn feed(&mut self, chunk: &str) -> Vec<SseEvent> {
        self.buf.push_str(chunk);
        let mut out = Vec::new();
        while let Some(i) = self.buf.find('\n') {
            let line: String = self.buf.drain(..=i).collect();
            let line = line.trim_end_matches(['\n', '\r']);
            if line.is_empty() {
                if !self.data.is_empty() {
                    out.push(SseEvent {
                        event: self.event.take(),
                        data: self.data.join("\n"),
                    });
                    self.data.clear();
                }
                self.event = None;
                continue;
            }
            if line.starts_with(':') {
                continue; // comentário (keep-alive)
            }
            let (field, value) = line.split_once(':').unwrap_or((line, ""));
            let value = value.strip_prefix(' ').unwrap_or(value);
            match field {
                "data" => self.data.push(value.into()),
                "event" => self.event = Some(value.into()),
                _ => {} // id, retry
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_em_pedacos() {
        let mut p = SseParser::default();
        assert!(p.feed(": oi\nevent: preco\ndata: {\"a\"").is_empty());
        let ev = p.feed(":1}\ndata: linha 2\r\n\r\ndata: x\n");
        assert_eq!(
            ev,
            vec![SseEvent {
                event: Some("preco".into()),
                data: "{\"a\":1}\nlinha 2".into()
            }]
        );
        assert_eq!(
            p.feed("\n"),
            vec![SseEvent {
                event: None,
                data: "x".into()
            }]
        );
    }

    #[test]
    fn tipo_pela_url_ou_metodo() {
        assert_eq!(Kind::of("GET", "wss://x"), Some(Kind::Ws));
        assert_eq!(Kind::of("ws", "{{base}}/socket"), Some(Kind::Ws));
        assert_eq!(Kind::of("SSE", "http://x/events"), Some(Kind::Sse));
        assert_eq!(Kind::of("GET", "http://x"), None);
    }
}
