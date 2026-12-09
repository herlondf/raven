//! A Messages API da Anthropic, chamada direto (não há SDK oficial em
//! Rust): respostas transmitidas, ferramentas e a lista de modelos. Assina
//! com uma chave de API (`x-api-key`) ou um token de acesso (`Bearer`).

use std::sync::atomic::AtomicBool;

use reqwest::blocking::Response;
use serde_json::{Value, json};

use super::chat::{ChatEvent, ChatMessage, ChatRequest, ChatTurn, Part, Role, Stop, ToolCall};
use super::http::{
    CHAT_TIMEOUT, LIST_TIMEOUT, client, join, read_json, require_model, send, stream_lines,
};
use super::{AiError, Provider};

pub const DEFAULT_URL: &str = "https://api.anthropic.com";
pub const DEFAULT_MODEL: &str = "claude-opus-5-5";
/// Onde se cria uma chave de API.
pub const KEYS_PAGE: &str = "https://platform.claude.com/settings/keys";

const VERSION: &str = "2023-06-01";
const MAX_TOKENS: u32 = 16000;
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

/// Como as requisições são assinadas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Auth {
    /// Uma chave de API do Console (`x-api-key`).
    Key(String),
    /// Um token de acesso obtido por fora (`Authorization: Bearer`).
    Bearer(String),
}

/// Quanto o modelo pensa antes de responder (`output_config.effort`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Effort {
    Low,
    #[default]
    Medium,
    High,
}

impl Effort {
    fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
        }
    }
}

/// Modelos antes do Claude 4.6 não aceitam raciocínio adaptativo nem esforço.
fn is_modern(model: &str) -> bool {
    let m = model.to_lowercase();
    !(m.starts_with("claude-3")
        || m.contains("-4-0")
        || m.contains("-4-1")
        || m.contains("-4-5")
        || m.starts_with("claude-sonnet-4-2")
        || m.starts_with("claude-opus-4-2"))
}

/// Modelos que aceitam o fallback no servidor quando um classificador de
/// segurança recusa.
fn takes_fallback(model: &str) -> bool {
    [
        "claude-opus-5-5",
        "claude-opus-5",
        "claude-sonnet-5-5",
        "claude-fable-5-1",
        "claude-fable-5-2",
    ]
    .contains(&model.trim())
}

// ----- Requisições -----

fn content_block(p: &Part) -> Option<Value> {
    Some(match p {
        Part::Text(t) if t.is_empty() => return None,
        Part::Text(t) => json!({"type": "text", "text": t}),
        Part::ToolCall(c) => {
            let input = if c.input.is_object() {
                c.input.clone()
            } else {
                json!({})
            };
            json!({"type": "tool_use", "id": c.id, "name": c.name, "input": input})
        }
        Part::ToolResult {
            id,
            content,
            is_error,
        } => json!({
            "type": "tool_result",
            "tool_use_id": id,
            "content": content,
            "is_error": is_error,
        }),
        Part::Raw(v) => v.clone(),
    })
}

/// O corpo da requisição. Os resultados de ferramenta de uma vez vão
/// primeiro na mensagem do usuário, todos juntos; as vezes do assistente
/// voltam como vieram.
pub(crate) fn body(model: &str, effort: Effort, req: &ChatRequest) -> Value {
    let messages: Vec<Value> = req
        .messages
        .iter()
        .map(|m| {
            let mut blocks: Vec<Value> = m.parts.iter().filter_map(content_block).collect();
            if m.role == Role::User {
                // Os resultados de ferramenta abrem a mensagem do usuário.
                blocks.sort_by_key(|b| b["type"] != "tool_result");
            }
            json!({
                "role": match m.role { Role::User => "user", Role::Assistant => "assistant" },
                "content": blocks,
            })
        })
        .collect();
    let model = model.trim();
    let mut body = json!({
        "model": model,
        "max_tokens": MAX_TOKENS,
        "stream": true,
        "messages": messages,
    });
    if !req.system.trim().is_empty() {
        body["system"] = json!(req.system);
    }
    if is_modern(model) {
        body["thinking"] = json!({"type": "adaptive"});
        body["output_config"] = json!({"effort": effort.as_str()});
    }
    if takes_fallback(model) {
        body["fallbacks"] = json!("default");
    }
    if !req.tools.is_empty() {
        body["tools"] = Value::Array(
            req.tools
                .iter()
                .map(|t| {
                    json!({
                        "name": t.name,
                        "description": t.description,
                        "input_schema": t.schema,
                    })
                })
                .collect(),
        );
    }
    body
}

/// O cabeçalho e o valor que assinam a requisição.
fn credentials(auth: &Auth) -> Result<(&'static str, String), AiError> {
    match auth {
        Auth::Key(k) | Auth::Bearer(k) if k.trim().is_empty() => {
            Err(AiError::Missing("a chave da API"))
        }
        Auth::Key(k) => Ok(("x-api-key", k.trim().to_owned())),
        Auth::Bearer(t) => Ok(("authorization", format!("Bearer {}", t.trim()))),
    }
}

fn post(url: &str, auth: &Auth, model: &str, body: &Value) -> Result<Response, AiError> {
    let (header, value) = credentials(auth)?;
    let mut req = client(CHAT_TIMEOUT)
        .post(url)
        .header("anthropic-version", VERSION)
        .header(reqwest::header::ACCEPT, "text/event-stream")
        .header(header, value)
        .json(body);
    if takes_fallback(model) {
        req = req.header("anthropic-beta", FALLBACK_BETA);
    }
    send(url, req)
}

fn parts(provider: &Provider) -> (&str, &Auth, &str, Effort) {
    match provider {
        Provider::Anthropic {
            url,
            auth,
            model,
            effort,
        } => (url, auth, model, *effort),
        _ => unreachable!("não é um provedor Anthropic"),
    }
}

/// Um bloco sendo transmitido.
struct Block {
    value: Value,
    /// Os pedaços `input_json_delta` de um bloco tool_use.
    json: String,
}

pub(crate) fn chat(
    provider: &Provider,
    req: &ChatRequest,
    cancel: &AtomicBool,
    on_event: &mut dyn FnMut(ChatEvent),
) -> Result<ChatTurn, AiError> {
    let (base, auth, model, effort) = parts(provider);
    require_model(model)?;
    let url = join(base, "v1/messages");
    let body = body(model, effort, req);
    let resp = post(&url, auth, model, &body)?;
    let mut blocks: Vec<Block> = Vec::new();
    let mut stop = Stop::EndTurn;
    stream_lines(resp, cancel, |l| {
        let Some(data) = l.strip_prefix("data:") else {
            return Ok(false);
        };
        let v: Value =
            serde_json::from_str(data.trim()).map_err(|e| AiError::BadReply(e.to_string()))?;
        match v["type"].as_str().unwrap_or_default() {
            "content_block_start" => {
                let i = v["index"].as_u64().unwrap_or(blocks.len() as u64) as usize;
                while blocks.len() <= i {
                    blocks.push(Block {
                        value: Value::Null,
                        json: String::new(),
                    });
                }
                blocks[i].value = v["content_block"].clone();
            }
            "content_block_delta" => {
                let i = v["index"].as_u64().unwrap_or(0) as usize;
                let Some(b) = blocks.get_mut(i) else {
                    return Ok(false);
                };
                let d = &v["delta"];
                match d["type"].as_str().unwrap_or_default() {
                    "text_delta" => {
                        let t = d["text"].as_str().unwrap_or_default();
                        append(&mut b.value, "text", t);
                        if !t.is_empty() {
                            on_event(ChatEvent::Text(t));
                        }
                    }
                    "input_json_delta" => b
                        .json
                        .push_str(d["partial_json"].as_str().unwrap_or_default()),
                    "thinking_delta" => append(
                        &mut b.value,
                        "thinking",
                        d["thinking"].as_str().unwrap_or(""),
                    ),
                    "signature_delta" => append(
                        &mut b.value,
                        "signature",
                        d["signature"].as_str().unwrap_or(""),
                    ),
                    _ => {}
                }
            }
            "content_block_stop" => {
                let i = v["index"].as_u64().unwrap_or(0) as usize;
                if let Some(b) = blocks.get_mut(i)
                    && b.value["type"] == "tool_use"
                {
                    let call = tool_call(b);
                    on_event(ChatEvent::ToolCall(&call));
                }
            }
            "message_delta" => {
                if let Some(r) = v.pointer("/delta/stop_reason").and_then(Value::as_str) {
                    stop = match r {
                        "end_turn" | "stop_sequence" => Stop::EndTurn,
                        "tool_use" => Stop::ToolUse,
                        "max_tokens" => Stop::MaxTokens,
                        "refusal" => Stop::Refusal(
                            v.pointer("/delta/stop_details/explanation")
                                .and_then(Value::as_str)
                                .map(str::to_owned),
                        ),
                        other => Stop::Other(other.to_owned()),
                    };
                }
            }
            "message_stop" => return Ok(true),
            "error" => {
                let msg = v
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .unwrap_or("erro");
                return Err(AiError::BadReply(msg.to_owned()));
            }
            _ => {}
        }
        Ok(false)
    })?;
    let parts = blocks
        .iter()
        .filter(|b| !b.value.is_null())
        .map(|b| match b.value["type"].as_str().unwrap_or_default() {
            "text" => Part::Text(b.value["text"].as_str().unwrap_or_default().to_owned()),
            "tool_use" => Part::ToolCall(tool_call(b)),
            _ => Part::Raw(b.value.clone()),
        })
        .collect();
    Ok(ChatTurn {
        message: ChatMessage {
            role: Role::Assistant,
            parts,
        },
        stop,
    })
}

fn append(v: &mut Value, key: &str, piece: &str) {
    let now = v[key].as_str().unwrap_or_default().to_owned();
    v[key] = Value::String(now + piece);
}

fn tool_call(b: &Block) -> ToolCall {
    let (input, invalid) = if b.json.trim().is_empty() {
        (
            b.value
                .get("input")
                .cloned()
                .filter(Value::is_object)
                .unwrap_or_else(|| json!({})),
            None,
        )
    } else {
        match serde_json::from_str(&b.json) {
            Ok(v) => (v, None),
            Err(e) => (
                Value::String(b.json.clone()),
                Some(format!("input is not valid JSON: {e}")),
            ),
        }
    };
    ToolCall {
        id: b.value["id"].as_str().unwrap_or_default().to_owned(),
        name: b.value["name"].as_str().unwrap_or_default().to_owned(),
        input,
        invalid,
    }
}

/// Um modelo e o nome para mostrar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    pub name: String,
}

/// Os modelos que a conta pode usar (`GET /v1/models`, todas as páginas).
pub fn models(base: &str, auth: &Auth) -> Result<Vec<Model>, AiError> {
    let mut out = Vec::new();
    let mut after = String::new();
    loop {
        let mut url = join(base, "v1/models?limit=1000");
        if !after.is_empty() {
            url.push_str("&after_id=");
            url.push_str(&after);
        }
        let (header, value) = credentials(auth)?;
        let req = client(LIST_TIMEOUT)
            .get(&url)
            .header("anthropic-version", VERSION)
            .header(header, value);
        let v = read_json(send(&url, req)?)?;
        let list = v["data"]
            .as_array()
            .ok_or_else(|| AiError::BadReply("sem lista de modelos".into()))?;
        for m in list {
            let Some(id) = m["id"].as_str() else { continue };
            out.push(Model {
                id: id.to_owned(),
                name: m["display_name"].as_str().unwrap_or(id).to_owned(),
            });
        }
        match (v["has_more"].as_bool(), v["last_id"].as_str()) {
            (Some(true), Some(last)) if !last.is_empty() && last != after => {
                after = last.to_owned()
            }
            _ => break,
        }
    }
    Ok(out)
}
