//! Conversas com ferramentas: a mesma requisição para todo provedor que
//! chama ferramentas (Anthropic, OpenAI e compatíveis, Ollama), e só texto
//! para ferramentas de linha de comando.
//!
//! Uma conversa é uma lista de [`ChatMessage`]s. [`chat`] a envia e devolve
//! a vez do assistente: texto, chamadas de ferramenta e, na Anthropic,
//! blocos guardados como vieram (raciocínio) para voltarem sem mudança.
//! Quem chama roda as ferramentas e acrescenta uma mensagem do usuário com
//! cada [`Part::ToolResult`] daquela vez.

use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};

use super::http::{
    CHAT_TIMEOUT, client, error_detail, is_event_stream, join, openai_post, read_text,
    require_model, send, stream_lines,
};
use super::{AiError, Provider};

/// Uma ferramenta que o modelo pode chamar. `schema` é o JSON Schema da entrada.
#[derive(Debug, Clone, PartialEq)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

/// Uma chamada que o modelo pediu.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub input: Value,
    /// Por que a entrada não bate com o schema da ferramenta (ou não é
    /// JSON, ou a ferramenta não existe). Responda com um resultado de erro.
    pub invalid: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Text(String),
    ToolCall(ToolCall),
    /// A resposta à chamada `id`.
    ToolResult {
        id: String,
        content: String,
        is_error: bool,
    },
    /// Um bloco do provedor guardado como chegou (blocos de raciocínio da
    /// Anthropic), devolvido sem mudança ao mesmo provedor.
    Raw(Value),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatMessage {
    pub role: Role,
    pub parts: Vec<Part>,
}

impl ChatMessage {
    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            parts: vec![Part::Text(text.into())],
        }
    }

    /// As partes de texto, juntas.
    pub fn text(&self) -> String {
        self.parts
            .iter()
            .filter_map(|p| match p {
                Part::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect()
    }

    pub fn tool_calls(&self) -> impl Iterator<Item = &ToolCall> {
        self.parts.iter().filter_map(|p| match p {
            Part::ToolCall(c) => Some(c),
            _ => None,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChatRequest {
    pub system: String,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<Tool>,
}

/// O que chega enquanto o modelo responde.
#[derive(Debug, PartialEq)]
pub enum ChatEvent<'a> {
    Text(&'a str),
    /// Uma chamada de ferramenta completa (enviada quando a entrada termina).
    ToolCall(&'a ToolCall),
}

/// Por que o modelo parou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// Terminou a resposta.
    EndTurn,
    /// Espera os resultados das chamadas de ferramenta.
    ToolUse,
    /// Acabaram os tokens de saída; a resposta está cortada.
    MaxTokens,
    /// Recusou; a explicação, quando o provedor deu uma.
    Refusal(Option<String>),
    Other(String),
}

/// A vez do assistente: acrescente `message` à conversa como está.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatTurn {
    pub message: ChatMessage,
    pub stop: Stop,
}

impl Provider {
    /// Se [`chat`] pode oferecer ferramentas a este provedor. Ferramentas
    /// de linha de comando só recebem texto.
    pub fn supports_tools(&self) -> bool {
        !matches!(self, Provider::Command { .. })
    }
}

/// Envia a conversa e devolve a próxima vez do assistente. `on_event`
/// recebe o texto conforme chega e cada chamada de ferramenta completa.
/// Para com [`AiError::Cancelled`] quando `cancel` é marcado.
pub fn chat(
    provider: &Provider,
    req: &ChatRequest,
    cancel: &AtomicBool,
    on_event: &mut dyn FnMut(ChatEvent),
) -> Result<ChatTurn, AiError> {
    let mut turn = match provider {
        Provider::Anthropic { .. } => super::anthropic::chat(provider, req, cancel, on_event)?,
        Provider::OpenAi { url, key, model } => {
            openai_chat(url, key, model, req, cancel, on_event)?
        }
        Provider::Ollama { url, model } => ollama_chat(url, model, req, cancel, on_event)?,
        Provider::Command { command } => {
            let prompt = transcript(req);
            let text = super::command::run(command, &prompt, cancel, &mut |t| {
                on_event(ChatEvent::Text(t))
            })?;
            ChatTurn {
                message: ChatMessage {
                    role: Role::Assistant,
                    parts: vec![Part::Text(text)],
                },
                stop: Stop::EndTurn,
            }
        }
    };
    for part in &mut turn.message.parts {
        if let Part::ToolCall(call) = part
            && call.invalid.is_none()
        {
            call.invalid = check_call(&req.tools, call);
        }
    }
    Ok(turn)
}

/// A conversa num texto só, para ferramentas que recebem um prompt.
fn transcript(req: &ChatRequest) -> String {
    let mut out = String::new();
    if !req.system.trim().is_empty() {
        out.push_str(req.system.trim_end());
        out.push_str("\n\n");
    }
    let single = req.messages.len() == 1;
    for m in &req.messages {
        let text = m.text();
        if text.trim().is_empty() {
            continue;
        }
        if !single {
            out.push_str(match m.role {
                Role::User => "User: ",
                Role::Assistant => "Assistant: ",
            });
        }
        out.push_str(text.trim_end());
        out.push_str("\n\n");
    }
    out.trim_end().to_owned()
}

fn check_call(tools: &[Tool], call: &ToolCall) -> Option<String> {
    match tools.iter().find(|t| t.name == call.name) {
        None => Some(format!("unknown tool {}", call.name)),
        Some(t) => validate(&t.schema, &call.input, "input").err(),
    }
}

/// Confere `value` contra as partes de JSON Schema que ferramentas usam:
/// `type`, `properties`, `required`, `additionalProperties: false`, `enum`,
/// `items`. As mensagens são para o modelo, em inglês como o JSON Schema.
pub fn validate(schema: &Value, value: &Value, at: &str) -> Result<(), String> {
    if let Some(options) = schema.get("enum").and_then(Value::as_array)
        && !options.contains(value)
    {
        return Err(format!(
            "{at} must be one of {}",
            Value::Array(options.clone())
        ));
    }
    let kinds: Vec<&str> = match schema.get("type") {
        Some(Value::String(s)) => vec![s.as_str()],
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    if !kinds.is_empty() && !kinds.iter().any(|k| is_kind(value, k)) {
        return Err(format!("{at} must be {}", kinds.join(" or ")));
    }
    if let Value::Object(map) = value {
        let props = schema.get("properties").and_then(Value::as_object);
        if let Some(required) = schema.get("required").and_then(Value::as_array) {
            for r in required.iter().filter_map(Value::as_str) {
                if !map.contains_key(r) {
                    return Err(format!("{at}.{r} is required"));
                }
            }
        }
        for (k, v) in map {
            match props.and_then(|p| p.get(k)) {
                Some(s) => validate(s, v, &format!("{at}.{k}"))?,
                None if schema.get("additionalProperties") == Some(&Value::Bool(false)) => {
                    return Err(format!("{at}.{k} is not allowed"));
                }
                None => {}
            }
        }
    }
    if let (Value::Array(items), Some(s)) = (value, schema.get("items")) {
        for (i, v) in items.iter().enumerate() {
            validate(s, v, &format!("{at}[{i}]"))?;
        }
    }
    Ok(())
}

fn is_kind(v: &Value, kind: &str) -> bool {
    match kind {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "null" => v.is_null(),
        "integer" => v.is_i64() || v.is_u64(),
        "number" => v.is_number(),
        _ => true,
    }
}

/// Lê a entrada de ferramenta enviada como texto JSON (OpenAI); texto
/// vazio é um objeto vazio.
fn parse_input(text: &str) -> (Value, Option<String>) {
    if text.trim().is_empty() {
        return (json!({}), None);
    }
    match serde_json::from_str(text) {
        Ok(v) => (v, None),
        Err(e) => (
            Value::String(text.to_owned()),
            Some(format!("input is not valid JSON: {e}")),
        ),
    }
}

// ----- OpenAI e servidores compatíveis (function calling) -----

fn openai_messages(req: &ChatRequest) -> Vec<Value> {
    let mut out = Vec::new();
    if !req.system.trim().is_empty() {
        out.push(json!({"role": "system", "content": req.system}));
    }
    for m in &req.messages {
        match m.role {
            Role::Assistant => {
                let calls: Vec<Value> = m
                    .tool_calls()
                    .map(|c| {
                        json!({
                            "id": c.id,
                            "type": "function",
                            "function": {"name": c.name, "arguments": c.input.to_string()},
                        })
                    })
                    .collect();
                let text = m.text();
                let mut msg = json!({"role": "assistant", "content": text});
                if !calls.is_empty() {
                    msg["tool_calls"] = Value::Array(calls);
                    if text.is_empty() {
                        msg["content"] = Value::Null;
                    }
                }
                out.push(msg);
            }
            Role::User => {
                for p in &m.parts {
                    if let Part::ToolResult {
                        id,
                        content,
                        is_error,
                    } = p
                    {
                        let content = if *is_error {
                            format!("Error: {content}")
                        } else {
                            content.clone()
                        };
                        out.push(json!({"role": "tool", "tool_call_id": id, "content": content}));
                    }
                }
                let text = m.text();
                if !text.is_empty() {
                    out.push(json!({"role": "user", "content": text}));
                }
            }
        }
    }
    out
}

fn function_tools(tools: &[Tool]) -> Value {
    Value::Array(
        tools
            .iter()
            .map(|t| {
                json!({
                    "type": "function",
                    "function": {
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.schema,
                    },
                })
            })
            .collect(),
    )
}

#[derive(Default)]
struct PendingCall {
    id: String,
    name: String,
    args: String,
}

fn openai_stop(reason: &str) -> Stop {
    match reason {
        "stop" | "" => Stop::EndTurn,
        "tool_calls" | "function_call" => Stop::ToolUse,
        "length" => Stop::MaxTokens,
        "content_filter" => Stop::Refusal(None),
        other => Stop::Other(other.to_owned()),
    }
}

fn openai_chat(
    base: &str,
    key: &str,
    model: &str,
    req: &ChatRequest,
    cancel: &AtomicBool,
    on_event: &mut dyn FnMut(ChatEvent),
) -> Result<ChatTurn, AiError> {
    require_model(model)?;
    let url = join(base, "chat/completions");
    let mut body = json!({
        "model": model.trim(),
        "messages": openai_messages(req),
        "stream": true,
    });
    if !req.tools.is_empty() {
        body["tools"] = function_tools(&req.tools);
    }
    let resp = openai_post(&url, key, &body)?;
    let streamed = is_event_stream(&resp);
    let mut text = String::new();
    let mut calls: Vec<PendingCall> = Vec::new();
    let mut reason = String::new();
    if streamed {
        stream_lines(resp, cancel, |l| {
            let Some(data) = l.strip_prefix("data:") else {
                return Ok(false);
            };
            let data = data.trim();
            if data == "[DONE]" {
                return Ok(true);
            }
            let v: Value =
                serde_json::from_str(data).map_err(|e| AiError::BadReply(e.to_string()))?;
            if v.get("error").is_some() {
                return Err(AiError::BadReply(error_detail(data)));
            }
            let choice = &v["choices"][0];
            if let Some(t) = choice.pointer("/delta/content").and_then(Value::as_str)
                && !t.is_empty()
            {
                text.push_str(t);
                on_event(ChatEvent::Text(t));
            }
            for c in choice
                .pointer("/delta/tool_calls")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let i = c.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                while calls.len() <= i {
                    calls.push(PendingCall::default());
                }
                let call = &mut calls[i];
                if let Some(id) = c.get("id").and_then(Value::as_str) {
                    call.id = id.to_owned();
                }
                if let Some(n) = c.pointer("/function/name").and_then(Value::as_str) {
                    call.name.push_str(n);
                }
                if let Some(a) = c.pointer("/function/arguments").and_then(Value::as_str) {
                    call.args.push_str(a);
                }
            }
            if let Some(r) = choice.get("finish_reason").and_then(Value::as_str) {
                reason = r.to_owned();
            }
            Ok(false)
        })?;
    } else {
        // Um servidor que ignorou `stream`: uma resposta JSON só.
        let raw = read_text(resp)?;
        let v: Value = serde_json::from_str(&raw).map_err(|e| AiError::BadReply(e.to_string()))?;
        let choice = v
            .pointer("/choices/0")
            .ok_or_else(|| AiError::BadReply(error_detail(&raw)))?;
        if let Some(t) = choice.pointer("/message/content").and_then(Value::as_str) {
            text = t.to_owned();
            on_event(ChatEvent::Text(t));
        }
        for c in choice
            .pointer("/message/tool_calls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            calls.push(PendingCall {
                id: c["id"].as_str().unwrap_or_default().to_owned(),
                name: c
                    .pointer("/function/name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                args: c
                    .pointer("/function/arguments")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            });
        }
        reason = choice["finish_reason"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
    }
    let mut parts = Vec::new();
    if !text.is_empty() {
        parts.push(Part::Text(text));
    }
    for (i, c) in calls.into_iter().enumerate() {
        let (input, invalid) = parse_input(&c.args);
        let id = if c.id.is_empty() {
            format!("call_{i}")
        } else {
            c.id
        };
        let call = ToolCall {
            id,
            name: c.name,
            input,
            invalid,
        };
        on_event(ChatEvent::ToolCall(&call));
        parts.push(Part::ToolCall(call));
    }
    let mut stop = openai_stop(&reason);
    if stop == Stop::EndTurn && parts.iter().any(|p| matches!(p, Part::ToolCall(_))) {
        stop = Stop::ToolUse;
    }
    Ok(ChatTurn {
        message: ChatMessage {
            role: Role::Assistant,
            parts,
        },
        stop,
    })
}

// ----- Ollama -----

fn ollama_messages(req: &ChatRequest) -> Vec<Value> {
    let mut out = Vec::new();
    if !req.system.trim().is_empty() {
        out.push(json!({"role": "system", "content": req.system}));
    }
    // O Ollama nomeia a ferramenta que o resultado responde, não o id.
    let name_of = |id: &str| {
        req.messages
            .iter()
            .flat_map(|m| m.tool_calls())
            .find(|c| c.id == id)
            .map(|c| c.name.clone())
            .unwrap_or_default()
    };
    for m in &req.messages {
        match m.role {
            Role::Assistant => {
                let calls: Vec<Value> = m
                    .tool_calls()
                    .map(|c| json!({"function": {"name": c.name, "arguments": c.input}}))
                    .collect();
                let mut msg = json!({"role": "assistant", "content": m.text()});
                if !calls.is_empty() {
                    msg["tool_calls"] = Value::Array(calls);
                }
                out.push(msg);
            }
            Role::User => {
                for p in &m.parts {
                    if let Part::ToolResult {
                        id,
                        content,
                        is_error,
                    } = p
                    {
                        let content = if *is_error {
                            format!("Error: {content}")
                        } else {
                            content.clone()
                        };
                        out.push(
                            json!({"role": "tool", "tool_name": name_of(id), "content": content}),
                        );
                    }
                }
                let text = m.text();
                if !text.is_empty() {
                    out.push(json!({"role": "user", "content": text}));
                }
            }
        }
    }
    out
}

fn ollama_chat(
    base: &str,
    model: &str,
    req: &ChatRequest,
    cancel: &AtomicBool,
    on_event: &mut dyn FnMut(ChatEvent),
) -> Result<ChatTurn, AiError> {
    require_model(model)?;
    let url = join(base, "api/chat");
    let mut body = json!({
        "model": model.trim(),
        "messages": ollama_messages(req),
        "stream": true,
    });
    if !req.tools.is_empty() {
        body["tools"] = function_tools(&req.tools);
    }
    let resp = send(&url, client(CHAT_TIMEOUT).post(&url).json(&body))?;
    let mut text = String::new();
    let mut calls = Vec::new();
    let mut reason = String::new();
    stream_lines(resp, cancel, |l| {
        let v: Value = serde_json::from_str(l).map_err(|e| AiError::BadReply(e.to_string()))?;
        if let Some(e) = v.get("error").and_then(Value::as_str) {
            return Err(AiError::BadReply(e.to_owned()));
        }
        if let Some(t) = v.pointer("/message/content").and_then(Value::as_str)
            && !t.is_empty()
        {
            text.push_str(t);
            on_event(ChatEvent::Text(t));
        }
        for c in v
            .pointer("/message/tool_calls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let input = c
                .pointer("/function/arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let (input, invalid) = match input {
                Value::String(s) => parse_input(&s),
                v => (v, None),
            };
            calls.push(ToolCall {
                id: format!("call_{}", calls.len()),
                name: c
                    .pointer("/function/name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                input,
                invalid,
            });
        }
        if let Some(r) = v.get("done_reason").and_then(Value::as_str) {
            reason = r.to_owned();
        }
        Ok(v.get("done").and_then(Value::as_bool).unwrap_or(false))
    })?;
    let mut parts = Vec::new();
    if !text.is_empty() {
        parts.push(Part::Text(text));
    }
    let has_calls = !calls.is_empty();
    for c in calls {
        on_event(ChatEvent::ToolCall(&c));
        parts.push(Part::ToolCall(c));
    }
    let stop = if has_calls {
        Stop::ToolUse
    } else {
        openai_stop(&reason)
    };
    Ok(ChatTurn {
        message: ChatMessage {
            role: Role::Assistant,
            parts,
        },
        stop,
    })
}
