//! Provedores de IA do Raven: a API da Anthropic, uma ferramenta de linha
//! de comando (Claude Code, Codex…), um servidor Ollama local ou qualquer
//! endpoint compatível com a OpenAI (OpenAI, Gemini, LM Studio, llama.cpp,
//! vLLM). [`complete`] transmite a resposta de qualquer um deles a um
//! prompt; [`chat::chat`] conduz uma conversa com ferramentas.
//!
//! Também as peças em comum: para onde os dados vão ([`Destination`]),
//! mascarar segredos antes de enviar ([`redact`]) e ler JSON de respostas
//! de modelos ([`json`]).
//!
//! A API é síncrona (HTTP com `reqwest::blocking`): chame de dentro de
//! `tokio::task::spawn_blocking`, nunca direto numa tarefa assíncrona.

pub mod anthropic;
pub mod chat;
#[cfg(test)]
mod chat_tests;
mod command;
mod http;
pub mod json;
pub mod redact;
pub mod secrets;
pub mod settings;
#[cfg(test)]
mod tests;

use std::sync::atomic::AtomicBool;

/// URL padrão de um servidor Ollama.
pub const DEFAULT_OLLAMA_URL: &str = "http://localhost:11434";
/// URL padrão de um servidor local compatível com a OpenAI (LM Studio).
pub const DEFAULT_OPENAI_URL: &str = "http://localhost:1234/v1";
/// A API da OpenAI.
pub const OPENAI_PLATFORM_URL: &str = "https://api.openai.com/v1";
/// O endpoint do Gemini compatível com a OpenAI.
pub const GEMINI_URL: &str = "https://generativelanguage.googleapis.com/v1beta/openai";
/// A API da Anthropic.
pub const DEFAULT_ANTHROPIC_URL: &str = anthropic::DEFAULT_URL;
/// O modelo padrão da Anthropic.
pub const DEFAULT_ANTHROPIC_MODEL: &str = anthropic::DEFAULT_MODEL;

/// Para onde as requisições vão e como.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Provider {
    /// Um programa rodado pelo shell, com o prompt na entrada padrão.
    Command { command: String },
    /// Um servidor Ollama (`/api/chat`, `/api/tags`).
    Ollama { url: String, model: String },
    /// Um servidor compatível com a OpenAI; `url` termina em `/v1` (LM
    /// Studio, llama.cpp, vLLM…) ou é o [`GEMINI_URL`]. A chave é opcional.
    OpenAi {
        url: String,
        key: String,
        model: String,
    },
    /// A Messages API da Anthropic em `url` (normalmente
    /// [`anthropic::DEFAULT_URL`]).
    Anthropic {
        url: String,
        auth: anthropic::Auth,
        model: String,
        effort: anthropic::Effort,
    },
}

/// Um prompt de sistema (instruções) e o pedido do usuário com o contexto.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Prompt {
    pub system: String,
    pub user: String,
}

impl Prompt {
    pub fn new(system: impl Into<String>, user: impl Into<String>) -> Self {
        Self {
            system: system.into(),
            user: user.into(),
        }
    }

    /// As duas partes num texto só, para ferramentas que recebem um prompt.
    pub fn joined(&self) -> String {
        if self.system.trim().is_empty() {
            return self.user.clone();
        }
        format!("{}\n\n{}", self.system.trim_end(), self.user)
    }

    pub fn len(&self) -> usize {
        self.system.len() + self.user.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Para onde vão os dados de uma requisição.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// Este computador ou a rede local (`host`).
    Local { host: String },
    /// Um serviço na internet: um nome conhecido ("OpenAI") ou o host.
    Remote { name: String },
    /// Uma ferramenta de linha de comando: `service` quando o Raven sabe
    /// para onde ela manda os dados (Claude Code: Anthropic), senão só o
    /// nome do programa.
    Tool {
        program: String,
        service: Option<String>,
    },
}

impl Destination {
    pub fn is_local(&self) -> bool {
        matches!(self, Destination::Local { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AiError {
    /// Falta um campo: "o modelo", "o comando", "a chave da API".
    #[error("falta informar {0}")]
    Missing(&'static str),
    #[error("não foi possível iniciar {program}: {detail}")]
    Start { program: String, detail: String },
    #[error("{program} falhou: {detail}")]
    Failed { program: String, detail: String },
    #[error("não foi possível conectar a {url}: {detail}")]
    Connect { url: String, detail: String },
    #[error("HTTP {status}: {detail}")]
    Http { status: u16, detail: String },
    #[error("resposta inesperada: {0}")]
    BadReply(String),
    #[error("a resposta veio vazia")]
    Empty,
    #[error("cancelado")]
    Cancelled,
    /// O modelo se recusou a responder.
    #[error("o modelo recusou: {0}")]
    Refused(String),
}

impl Provider {
    /// Para onde vão as requisições.
    pub fn destination(&self) -> Destination {
        match self {
            Provider::Command { command } => {
                let program = program_name(command);
                let service = known_tool(&program).map(str::to_owned);
                if service.as_deref() == Some("") {
                    return Destination::Local {
                        host: "localhost".into(),
                    };
                }
                Destination::Tool { program, service }
            }
            Provider::Ollama { url, .. }
            | Provider::OpenAi { url, .. }
            | Provider::Anthropic { url, .. } => url_destination(url),
        }
    }

    /// O modelo pedido, se o provedor tem um.
    pub fn model(&self) -> Option<&str> {
        match self {
            Provider::Command { .. } => None,
            Provider::Ollama { model, .. }
            | Provider::OpenAi { model, .. }
            | Provider::Anthropic { model, .. } => Some(model),
        }
    }
}

/// Envia `prompt` e devolve a resposta; `on_text` recebe cada pedaço assim
/// que chega. Para com [`AiError::Cancelled`] quando `cancel` é marcado.
pub fn complete(
    provider: &Provider,
    prompt: &Prompt,
    cancel: &AtomicBool,
    on_text: &mut dyn FnMut(&str),
) -> Result<String, AiError> {
    let out = match provider {
        Provider::Command { command } => command::run(command, &prompt.joined(), cancel, on_text)?,
        Provider::Ollama { url, model } => http::ollama_chat(url, model, prompt, cancel, on_text)?,
        Provider::OpenAi { url, key, model } => {
            http::openai_chat(url, key, model, prompt, cancel, on_text)?
        }
        Provider::Anthropic { .. } => {
            let req = chat::ChatRequest {
                system: prompt.system.clone(),
                messages: vec![chat::ChatMessage::user(prompt.user.clone())],
                tools: Vec::new(),
            };
            let turn = chat::chat(provider, &req, cancel, &mut |e| {
                if let chat::ChatEvent::Text(t) = e {
                    on_text(t)
                }
            })?;
            if let chat::Stop::Refusal(why) = turn.stop {
                return Err(AiError::Refused(why.unwrap_or_default()));
            }
            turn.message.text()
        }
    };
    if out.trim().is_empty() {
        return Err(AiError::Empty);
    }
    Ok(out)
}

/// Os modelos que um servidor oferece (vazio para ferramentas de linha de
/// comando). A lista da OpenAI fica só com modelos de chat; a do Gemini,
/// com os nomes sem `models/`.
pub fn models(provider: &Provider) -> Result<Vec<String>, AiError> {
    match provider {
        Provider::Command { .. } => Ok(Vec::new()),
        Provider::Ollama { url, .. } => http::ollama_models(url),
        Provider::OpenAi { url, key, .. } => {
            let mut list = http::openai_models(url, key)?;
            if url_host(url) == "api.openai.com" {
                list.retain(|m| is_openai_chat_model(m));
                list.sort();
            }
            if url_host(url) == "generativelanguage.googleapis.com" {
                list = gemini_chat_models(list);
            }
            Ok(list)
        }
        Provider::Anthropic { url, auth, .. } => Ok(anthropic::models(url, auth)?
            .into_iter()
            .map(|m| m.id)
            .collect()),
    }
}

/// Se o id de um modelo da OpenAI é de chat (a lista também traz
/// embeddings, voz, imagens…).
pub fn is_openai_chat_model(id: &str) -> bool {
    let id = id.to_lowercase();
    let chat = id.starts_with("gpt-")
        || id.starts_with("chatgpt-")
        || id.starts_with('o') && id[1..].starts_with(|c: char| c.is_ascii_digit());
    let other = [
        "audio",
        "realtime",
        "tts",
        "transcribe",
        "image",
        "search",
        "embedding",
        "instruct",
        "moderation",
    ];
    chat && !other.iter().any(|o| id.contains(o))
}

/// A lista do Gemini chama os modelos de `models/gemini-…` e traz também
/// modelos de embedding e imagem; o chat usa o nome sem o prefixo.
pub fn gemini_chat_models(list: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = list
        .into_iter()
        .map(|m| m.strip_prefix("models/").map(str::to_owned).unwrap_or(m))
        .filter(|m| {
            m.starts_with("gemini")
                && !["embedding", "image", "tts", "audio", "live"]
                    .iter()
                    .any(|w| m.contains(w))
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// O que o "Testar conexão" encontrou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    /// O servidor respondeu com estes modelos.
    Models(Vec<String>),
    /// O programa foi encontrado neste caminho.
    Program(String),
}

/// Confere que o provedor responde, sem enviar dado nenhum.
pub fn test(provider: &Provider) -> Result<Check, AiError> {
    match provider {
        Provider::Command { command } => {
            let program = command.split_whitespace().next().unwrap_or_default();
            if program.is_empty() {
                return Err(AiError::Missing("o comando"));
            }
            command::find_program(program)
                .map(|p| Check::Program(p.display().to_string()))
                .ok_or_else(|| AiError::Start {
                    program: program.to_owned(),
                    detail: "não encontrado no PATH".into(),
                })
        }
        _ => models(provider).map(Check::Models),
    }
}

/// Tira o raciocínio `<think>…</think>` que alguns modelos locais escrevem
/// antes da resposta. Um bloco não fechado também sai.
pub fn strip_thinking(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("<think>") {
        out.push_str(&rest[..start]);
        match rest[start..].find("</think>") {
            Some(end) => rest = &rest[start + end + "</think>".len()..],
            None => return out.trim_start().to_owned(),
        }
    }
    out.push_str(rest);
    out.trim_start().to_owned()
}

/// Se o modelo ainda está dentro de um bloco `<think>`.
pub fn is_thinking(text: &str) -> bool {
    text.rfind("<think>")
        .is_some_and(|i| !text[i..].contains("</think>"))
}

/// Corta `text` em no máximo `max_kb` KiB, no fim de uma linha, avisando.
/// Devolve o texto e se ele foi cortado.
pub fn cap(text: &str, max_kb: usize) -> (String, bool) {
    cap_bytes(text, max_kb.saturating_mul(1024))
}

fn cap_bytes(text: &str, max: usize) -> (String, bool) {
    if text.len() <= max {
        return (text.to_owned(), false);
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let end = text[..end].rfind('\n').map_or(end, |i| i + 1);
    (format!("{}[… cortado: longo demais]\n", &text[..end]), true)
}

fn program_name(command: &str) -> String {
    let first = command.split_whitespace().next().unwrap_or_default();
    let name = first.rsplit(['/', '\\']).next().unwrap_or(first);
    let name = name.to_lowercase();
    for ext in [".exe", ".cmd", ".bat"] {
        if let Some(stem) = name.strip_suffix(ext) {
            return stem.to_owned();
        }
    }
    name
}

/// O serviço para onde uma ferramenta conhecida manda os dados; `""` para
/// ferramentas que rodam o modelo neste computador.
fn known_tool(program: &str) -> Option<&'static str> {
    Some(match program {
        "claude" => "Anthropic",
        "codex" | "openai" => "OpenAI",
        "gemini" => "Google",
        "copilot" | "gh" => "GitHub",
        "ollama" | "llamafile" | "llama-cli" => "",
        _ => return None,
    })
}

/// O host de uma URL `http(s)://host:porta/caminho`.
pub fn url_host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    if let Some(v6) = authority.strip_prefix('[') {
        return v6.split(']').next().unwrap_or_default().to_lowercase();
    }
    authority
        .split(':')
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

/// Se `host` é este computador ou um endereço de rede privada.
pub fn is_local_host(host: &str) -> bool {
    if matches!(
        host,
        "localhost" | "::1" | "0.0.0.0" | "host.docker.internal"
    ) || host.ends_with(".local")
        || host.ends_with(".localhost")
        || host.ends_with(".lan")
        || host.ends_with(".internal")
        || host.ends_with(".home.arpa")
        || !host.contains('.') && !host.contains(':') && !host.is_empty()
    {
        return true;
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
            std::net::IpAddr::V6(v6) => v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00,
        };
    }
    false
}

fn url_destination(url: &str) -> Destination {
    let host = url_host(url);
    if is_local_host(&host) {
        return Destination::Local { host };
    }
    let known = [
        ("api.openai.com", "OpenAI"),
        ("openrouter.ai", "OpenRouter"),
        ("api.anthropic.com", "Anthropic"),
        ("api.groq.com", "Groq"),
        ("api.mistral.ai", "Mistral"),
        ("api.deepseek.com", "DeepSeek"),
        ("api.together.xyz", "Together AI"),
        ("generativelanguage.googleapis.com", "Google"),
        ("api.x.ai", "xAI"),
    ];
    let name = known
        .iter()
        .find(|(h, _)| host == *h)
        .map_or(host.clone(), |(_, n)| (*n).to_owned());
    Destination::Remote { name }
}
