//! Servidores Ollama e compatíveis com a OpenAI, com respostas transmitidas.
//! Também o cliente HTTP comum a todos os provedores.

use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use reqwest::blocking::{Client, RequestBuilder, Response};
use serde_json::{Value, json};

use super::{AiError, Prompt};

/// Tempo para responder a um chat: modelos locais podem levar minutos para
/// carregar antes da primeira palavra.
pub(crate) const CHAT_TIMEOUT: Duration = Duration::from_secs(600);
/// Tempo para listar modelos.
pub(crate) const LIST_TIMEOUT: Duration = Duration::from_secs(15);

/// Um cliente que espera até `timeout` pelo cabeçalho da resposta e por
/// cada leitura do corpo.
pub(crate) fn client(timeout: Duration) -> Client {
    Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout)
        .user_agent("raven-api-client")
        .build()
        .unwrap_or_else(|_| Client::new())
}

pub(crate) fn join(base: &str, path: &str) -> String {
    format!("{}/{}", base.trim().trim_end_matches('/'), path)
}

/// O motivo de uma falha de conexão, sem a URL repetida.
fn connect_error(url: &str, e: reqwest::Error) -> AiError {
    let detail = if e.is_timeout() {
        "tempo esgotado".to_owned()
    } else {
        let mut inner: &dyn std::error::Error = &e;
        while let Some(source) = inner.source() {
            inner = source;
        }
        inner.to_string()
    };
    AiError::Connect {
        url: url.to_owned(),
        detail,
    }
}

/// A parte legível de um corpo de erro: `{"error": "…"}` (Ollama) ou
/// `{"error": {"message": "…"}}` (OpenAI, Anthropic), senão o texto.
pub(crate) fn error_detail(text: &str) -> String {
    let detail = serde_json::from_str::<Value>(text).ok().and_then(|v| {
        let e = v.get("error")?;
        e.as_str()
            .or_else(|| e.get("message").and_then(Value::as_str))
            .map(str::to_owned)
    });
    let text = detail.unwrap_or_else(|| text.trim().to_owned());
    text.chars().take(400).collect()
}

/// Envia a requisição; um status fora de 2xx vira [`AiError::Http`].
pub(crate) fn send(url: &str, req: RequestBuilder) -> Result<Response, AiError> {
    let resp = req.send().map_err(|e| connect_error(url, e))?;
    let status = resp.status().as_u16();
    if (200..300).contains(&status) {
        return Ok(resp);
    }
    let text = resp.text().unwrap_or_default();
    Err(AiError::Http {
        status,
        detail: error_detail(&text),
    })
}

/// O corpo inteiro como JSON.
pub(crate) fn read_json(resp: Response) -> Result<Value, AiError> {
    let text = read_text(resp)?;
    serde_json::from_str(&text).map_err(|e| AiError::BadReply(e.to_string()))
}

pub(crate) fn read_text(mut resp: Response) -> Result<String, AiError> {
    let mut text = String::new();
    resp.read_to_string(&mut text)
        .map_err(|e| AiError::BadReply(e.to_string()))?;
    Ok(text)
}

/// Se a resposta veio como eventos (SSE); um servidor sem `Content-Type`
/// conta como transmitido.
pub(crate) fn is_event_stream(resp: &Response) -> bool {
    resp.headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_none_or(|t| t.contains("event-stream"))
}

fn get_json(url: &str, key: &str) -> Result<Value, AiError> {
    let mut req = client(LIST_TIMEOUT).get(url);
    if !key.trim().is_empty() {
        req = req.bearer_auth(key.trim());
    }
    read_json(send(url, req)?)
}

fn messages(prompt: &Prompt) -> Value {
    let mut list = Vec::new();
    if !prompt.system.trim().is_empty() {
        list.push(json!({"role": "system", "content": prompt.system}));
    }
    list.push(json!({"role": "user", "content": prompt.user}));
    Value::Array(list)
}

/// Lê um corpo transmitido linha a linha; `line` devolve `Ok(true)` no fim.
pub(crate) fn stream_lines(
    resp: Response,
    cancel: &AtomicBool,
    mut line: impl FnMut(&str) -> Result<bool, AiError>,
) -> Result<(), AiError> {
    let reader = BufReader::new(resp);
    for l in reader.lines() {
        if cancel.load(Ordering::Relaxed) {
            return Err(AiError::Cancelled);
        }
        let l = l.map_err(|e| AiError::BadReply(e.to_string()))?;
        if l.trim().is_empty() {
            continue;
        }
        if line(l.trim())? {
            break;
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(AiError::Cancelled);
    }
    Ok(())
}

pub(crate) fn require_model(model: &str) -> Result<(), AiError> {
    if model.trim().is_empty() {
        return Err(AiError::Missing("o modelo"));
    }
    Ok(())
}

pub(crate) fn ollama_chat(
    base: &str,
    model: &str,
    prompt: &Prompt,
    cancel: &AtomicBool,
    on_text: &mut dyn FnMut(&str),
) -> Result<String, AiError> {
    require_model(model)?;
    let url = join(base, "api/chat");
    let body = json!({
        "model": model.trim(),
        "messages": messages(prompt),
        "stream": true,
    });
    let resp = send(&url, client(CHAT_TIMEOUT).post(&url).json(&body))?;
    let mut out = String::new();
    stream_lines(resp, cancel, |l| {
        let v: Value = serde_json::from_str(l).map_err(|e| AiError::BadReply(e.to_string()))?;
        if let Some(e) = v.get("error").and_then(Value::as_str) {
            return Err(AiError::BadReply(e.to_owned()));
        }
        if let Some(t) = v.pointer("/message/content").and_then(Value::as_str)
            && !t.is_empty()
        {
            out.push_str(t);
            on_text(t);
        }
        Ok(v.get("done").and_then(Value::as_bool).unwrap_or(false))
    })?;
    Ok(out)
}

pub(crate) fn ollama_models(base: &str) -> Result<Vec<String>, AiError> {
    let v = get_json(&join(base, "api/tags"), "")?;
    let list = v
        .get("models")
        .and_then(Value::as_array)
        .ok_or_else(|| AiError::BadReply("sem lista de modelos".into()))?;
    Ok(list
        .iter()
        .filter_map(|m| m.get("name").or_else(|| m.get("model")))
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect())
}

/// Uma requisição de chat a um servidor compatível com a OpenAI.
pub(crate) fn openai_post(url: &str, key: &str, body: &Value) -> Result<Response, AiError> {
    let mut req = client(CHAT_TIMEOUT)
        .post(url)
        .header(reqwest::header::ACCEPT, "text/event-stream")
        .json(body);
    if !key.trim().is_empty() {
        req = req.bearer_auth(key.trim());
    }
    send(url, req)
}

pub(crate) fn openai_chat(
    base: &str,
    key: &str,
    model: &str,
    prompt: &Prompt,
    cancel: &AtomicBool,
    on_text: &mut dyn FnMut(&str),
) -> Result<String, AiError> {
    require_model(model)?;
    let url = join(base, "chat/completions");
    let body = json!({
        "model": model.trim(),
        "messages": messages(prompt),
        "stream": true,
    });
    let resp = openai_post(&url, key, &body)?;
    if !is_event_stream(&resp) {
        // Um servidor que ignorou `stream`: uma resposta JSON só.
        let text = read_text(resp)?;
        let v: Value = serde_json::from_str(&text).map_err(|e| AiError::BadReply(e.to_string()))?;
        let t = v
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .ok_or_else(|| AiError::BadReply(error_detail(&text)))?;
        on_text(t);
        return Ok(t.to_owned());
    }
    let mut out = String::new();
    stream_lines(resp, cancel, |l| {
        let Some(data) = l.strip_prefix("data:") else {
            return Ok(false);
        };
        let data = data.trim();
        if data == "[DONE]" {
            return Ok(true);
        }
        let v: Value = serde_json::from_str(data).map_err(|e| AiError::BadReply(e.to_string()))?;
        if v.get("error").is_some() {
            return Err(AiError::BadReply(error_detail(data)));
        }
        if let Some(t) = v
            .pointer("/choices/0/delta/content")
            .and_then(Value::as_str)
            && !t.is_empty()
        {
            out.push_str(t);
            on_text(t);
        }
        Ok(false)
    })?;
    Ok(out)
}

pub(crate) fn openai_models(base: &str, key: &str) -> Result<Vec<String>, AiError> {
    let v = get_json(&join(base, "models"), key)?;
    let list = v
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| AiError::BadReply("sem lista de modelos".into()))?;
    Ok(list
        .iter()
        .filter_map(|m| m.get("id").and_then(Value::as_str))
        .map(str::to_owned)
        .collect())
}
