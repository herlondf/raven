//! Assistente de IA dentro do app: conversa com um provedor (`raven-ai`) e usa as
//! mesmas ferramentas do servidor MCP.
//!
//! - Ferramentas de leitura rodam direto. As que mudam algo (criar, editar, apagar,
//!   enviar requisição, mexer em ambiente…) viram um cartão e esperam o OK do usuário.
//! - Antes de cada mudança aprovada, guarda os arquivos do workspace na memória
//!   (ponto de restauração); `undo` volta a como estavam.
//! - Tudo o que sai para o provedor passa pelo mascaramento: valores de variáveis
//!   secretas, headers de autenticação e as regras de segredo do `raven-ai`.
//! - A conversa fica só na memória.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use raven_ai::chat::{self, ChatEvent, ChatMessage, ChatRequest, Part, Role, Tool, ToolCall};
use raven_ai::{Provider, redact};
use raven_core::Session;
use serde::Serialize;
use serde_json::{Value, json};

/// Voltas do modelo por mensagem (cada volta pode chamar várias ferramentas).
const MAX_STEPS: usize = 24;
/// Resultado de ferramenta mandado ao modelo (depois de mascarar).
const TOOL_RESULT_MAX: usize = 24 * 1024;
/// Saída mostrada na tela, no cartão ou na linha da ferramenta.
const SHOWN_MAX: usize = 4000;
/// Arquivo maior que isso fica fora do ponto de restauração.
const SNAPSHOT_FILE_MAX: u64 = 5 * 1024 * 1024;

/// O que vai para a tela (evento "assistant").
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Text {
        delta: String,
    },
    Tool {
        id: String,
        name: String,
        label: String,
        status: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        output: Option<String>,
    },
    Card {
        id: String,
        name: String,
        label: String,
        reason: String,
        args: Value,
        danger: bool,
    },
    CardState {
        id: String,
        state: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        output: Option<String>,
        undo: bool,
    },
    Notice {
        text: String,
    },
    Error {
        message: String,
    },
    Done,
}

/// Como a ferramenta é tratada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Só lê: roda sem perguntar.
    Read,
    /// Muda algo: pede o OK.
    Write,
    /// Muda e pode apagar ou sobrescrever dados: pede o OK com aviso.
    Danger,
    /// Fora do assistente (mexe no app, não no workspace).
    Hidden,
}

pub fn kind(name: &str, args: &Value) -> Kind {
    match name {
        "workspace_info"
        | "list_collections"
        | "open_request"
        | "docs"
        | "compare_responses"
        | "stream_messages"
        | "cookies"
        | "generate_code"
        | "list_variables"
        | "list_environments"
        | "get_environment"
        | "history"
        | "list_monitors"
        | "list_webhook_events" => Kind::Read,
        "git" => match args.get("action").and_then(Value::as_str) {
            Some("status") | Some("diff") | None => Kind::Read,
            _ => Kind::Write,
        },
        "delete_item" | "delete_cookies" | "delete_monitor" | "set_environment" => Kind::Danger,
        "open_workspace" | "create_workspace" | "set_recording_mode" => Kind::Hidden,
        _ => Kind::Write,
    }
}

/// Resumo de uma linha: título da ferramenta e o argumento principal.
fn label(titles: &HashMap<String, String>, call: &ToolCall) -> String {
    let title = titles
        .get(&call.name)
        .cloned()
        .unwrap_or_else(|| call.name.clone());
    let main = [
        "path", "folder", "name", "target", "url", "action", "file", "id",
    ]
    .iter()
    .find_map(|k| call.input.get(*k).and_then(Value::as_str))
    .filter(|v| !v.is_empty());
    match main {
        Some(v) => format!("{title} · {v}"),
        None => title,
    }
}

/// Arquivos do workspace guardados antes de uma mudança.
struct Snapshot {
    root: PathBuf,
    files: BTreeMap<PathBuf, Vec<u8>>,
}

impl Snapshot {
    fn take(root: &Path) -> Snapshot {
        let mut files = BTreeMap::new();
        walk(root, root, &mut files);
        Snapshot {
            root: root.into(),
            files,
        }
    }

    /// Volta os arquivos: regrava os que mudaram e apaga os que surgiram depois.
    fn restore(&self) -> std::io::Result<()> {
        let mut now = BTreeMap::new();
        walk(&self.root, &self.root, &mut now);
        for path in now.keys() {
            if !self.files.contains_key(path) {
                std::fs::remove_file(self.root.join(path))?;
            }
        }
        for (path, data) in &self.files {
            if now.get(path) != Some(data) {
                let full = self.root.join(path);
                if let Some(dir) = full.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                std::fs::write(full, data)?;
            }
        }
        remove_empty_dirs(&self.root.join("collections"));
        Ok(())
    }
}

fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let path = e.path();
        let name = e.file_name();
        let name = name.to_string_lossy();
        // .git e a pasta interna do Raven (histórico, lixeira) ficam de fora.
        if name == ".git" || name == ".raven" || name == "node_modules" {
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        if meta.is_dir() {
            walk(root, &path, out);
        } else if meta.len() <= SNAPSHOT_FILE_MAX
            && let Ok(data) = std::fs::read(&path)
            && let Ok(rel) = path.strip_prefix(root)
        {
            out.insert(rel.into(), data);
        }
    }
}

fn remove_empty_dirs(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        if e.path().is_dir() {
            remove_empty_dirs(&e.path());
            let _ = std::fs::remove_dir(e.path());
        }
    }
}

/// Uma chamada esperando a decisão do usuário.
struct Pending {
    card: String,
    call: ToolCall,
    decision: Option<bool>,
}

#[derive(Default)]
struct State {
    messages: Vec<ChatMessage>,
    /// Resultados já prontos da volta que parou esperando cartões.
    results: Vec<Part>,
    pending: Vec<Pending>,
    restores: HashMap<String, Snapshot>,
    running: bool,
    context_sent: bool,
    /// Avisos para o modelo na próxima mensagem (ex.: o usuário desfez uma ação).
    notes: Vec<String>,
}

/// Quem chama diz como falar com o provedor e em que idioma responder.
#[derive(Debug, Clone)]
pub struct Setup {
    pub provider: Provider,
    /// "pt" ou "en".
    pub lang: String,
    pub max_kb: usize,
}

pub type Emit = Arc<dyn Fn(Event) + Send + Sync>;

pub struct Assistant {
    session: Arc<Session>,
    scanner: raven_ai::secrets::Scanner,
    emit: Emit,
    state: Mutex<State>,
    cancel: Arc<AtomicBool>,
    seq: AtomicU64,
}

impl Assistant {
    pub fn new(session: Arc<Session>, emit: Emit) -> Arc<Self> {
        Arc::new(Self {
            session,
            scanner: raven_ai::secrets::Scanner::default(),
            emit,
            state: Mutex::new(State::default()),
            cancel: Arc::new(AtomicBool::new(false)),
            seq: AtomicU64::new(0),
        })
    }

    fn id(&self, prefix: &str) -> String {
        format!("{prefix}{}", self.seq.fetch_add(1, Ordering::Relaxed) + 1)
    }

    /// Esquece a conversa (e os pontos de restauração).
    pub fn reset(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        *self.state.lock().unwrap() = State::default();
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Mensagem nova do usuário. `attachments` já vem em texto (requisição, resposta).
    pub async fn send(
        self: &Arc<Self>,
        setup: Setup,
        text: String,
        attachments: Vec<(String, String)>,
    ) {
        {
            let mut st = self.state.lock().unwrap();
            if st.running {
                (self.emit)(Event::Error {
                    message: "o assistente ainda está respondendo".into(),
                });
                return;
            }
            // Cartões esperando: a mensagem nova recusa todos.
            let mut parts = std::mem::take(&mut st.results);
            for p in std::mem::take(&mut st.pending) {
                (self.emit)(Event::CardState {
                    id: p.card.clone(),
                    state: "declined",
                    output: None,
                    undo: false,
                });
                parts.push(Part::ToolResult {
                    id: p.call.id,
                    content: "O usuário não aprovou esta ação.".into(),
                    is_error: true,
                });
            }
            let mut body = String::new();
            for n in std::mem::take(&mut st.notes) {
                body.push_str(&format!("<aviso>{n}</aviso>\n"));
            }
            if !st.context_sent {
                body.push_str(&self.context());
                st.context_sent = true;
            }
            for (name, content) in &attachments {
                body.push_str(&format!("<anexo nome=\"{name}\">\n{content}\n</anexo>\n\n"));
            }
            body.push_str(&text);
            parts.push(Part::Text(self.mask(&body, setup.max_kb)));
            st.messages.push(ChatMessage {
                role: Role::User,
                parts,
            });
            st.running = true;
        }
        self.cancel.store(false, Ordering::Relaxed);
        self.clone().run(setup).await;
    }

    /// Resposta do usuário a um cartão.
    pub async fn decide(self: &Arc<Self>, setup: Setup, card: &str, approve: bool) {
        let ready = {
            let mut st = self.state.lock().unwrap();
            let Some(p) = st.pending.iter_mut().find(|p| p.card == card) else {
                return;
            };
            p.decision = Some(approve);
            st.pending.iter().all(|p| p.decision.is_some())
        };
        if !approve {
            (self.emit)(Event::CardState {
                id: card.into(),
                state: "declined",
                output: None,
                undo: false,
            });
        }
        if !ready {
            return;
        }
        // Todos decididos: roda os aprovados, na ordem, e devolve tudo ao modelo.
        let (pending, mut parts) = {
            let mut st = self.state.lock().unwrap();
            st.running = true;
            (
                std::mem::take(&mut st.pending),
                std::mem::take(&mut st.results),
            )
        };
        for p in pending {
            if p.decision != Some(true) {
                parts.push(Part::ToolResult {
                    id: p.call.id,
                    content: "O usuário não aprovou esta ação. Não tente de novo sem ele pedir."
                        .into(),
                    is_error: true,
                });
                continue;
            }
            (self.emit)(Event::CardState {
                id: p.card.clone(),
                state: "running",
                output: None,
                undo: false,
            });
            let snapshot = self
                .session
                .workspace()
                .ok()
                .map(|ws| Snapshot::take(&ws.root));
            let (ok, out) = self.execute(&p.call).await;
            let undo = ok && snapshot.is_some();
            if let (true, Some(snap)) = (ok, snapshot) {
                self.state
                    .lock()
                    .unwrap()
                    .restores
                    .insert(p.card.clone(), snap);
            }
            (self.emit)(Event::CardState {
                id: p.card.clone(),
                state: if ok { "done" } else { "failed" },
                output: Some(shown(&out)),
                undo,
            });
            parts.push(Part::ToolResult {
                id: p.call.id,
                content: self.mask(&out, setup.max_kb.min(TOOL_RESULT_MAX / 1024)),
                is_error: !ok,
            });
        }
        self.state.lock().unwrap().messages.push(ChatMessage {
            role: Role::User,
            parts,
        });
        self.cancel.store(false, Ordering::Relaxed);
        self.clone().run(setup).await;
    }

    /// Volta os arquivos do workspace a como estavam antes do cartão `card`.
    pub fn undo(&self, card: &str) -> Result<(), String> {
        let snap = self
            .state
            .lock()
            .unwrap()
            .restores
            .remove(card)
            .ok_or_else(|| "esse ponto de restauração não existe mais".to_string())?;
        snap.restore()
            .map_err(|e| format!("não foi possível desfazer: {e}"))?;
        self.state.lock().unwrap().notes.push(
            "O usuário desfez uma ação sua: os arquivos do workspace voltaram a como estavam antes dela. Confira antes de seguir.".into(),
        );
        self.session.refresh_after_external_change();
        Ok(())
    }

    async fn run(self: Arc<Self>, setup: Setup) {
        let (tools, titles) = tools_for(&setup.provider);
        let system = system_prompt(&setup.lang, self.session.info().map(|i| i.name));
        for _ in 0..MAX_STEPS {
            let req = ChatRequest {
                system: system.clone(),
                messages: self.state.lock().unwrap().messages.clone(),
                tools: tools.clone(),
            };
            let provider = setup.provider.clone();
            let cancel = self.cancel.clone();
            let emit = self.emit.clone();
            let turn = tokio::task::spawn_blocking(move || {
                chat::chat(&provider, &req, &cancel, &mut |ev| {
                    if let ChatEvent::Text(t) = ev {
                        emit(Event::Text {
                            delta: t.to_string(),
                        });
                    }
                })
            })
            .await;
            let turn = match turn {
                Ok(Ok(t)) => t,
                Ok(Err(e)) => return self.finish(Some(e.to_string())),
                Err(e) => return self.finish(Some(e.to_string())),
            };
            let calls: Vec<ToolCall> = turn.message.tool_calls().cloned().collect();
            let reason = turn.message.text();
            self.state.lock().unwrap().messages.push(turn.message);
            if calls.is_empty() {
                return self.finish(None);
            }
            let mut parts = Vec::new();
            let mut waiting = Vec::new();
            for call in calls {
                if let Some(why) = &call.invalid {
                    parts.push(Part::ToolResult {
                        id: call.id.clone(),
                        content: format!("Chamada inválida: {why}"),
                        is_error: true,
                    });
                    continue;
                }
                match kind(&call.name, &call.input) {
                    Kind::Hidden => parts.push(Part::ToolResult {
                        id: call.id.clone(),
                        content: "Esta ferramenta não está disponível no assistente.".into(),
                        is_error: true,
                    }),
                    Kind::Read => {
                        let id = self.id("t");
                        let lbl = label(&titles, &call);
                        (self.emit)(Event::Tool {
                            id: id.clone(),
                            name: call.name.clone(),
                            label: lbl.clone(),
                            status: "running",
                            output: None,
                        });
                        let (ok, out) = self.execute(&call).await;
                        let masked = self.mask(&out, TOOL_RESULT_MAX / 1024);
                        (self.emit)(Event::Tool {
                            id,
                            name: call.name.clone(),
                            label: lbl,
                            status: if ok { "ok" } else { "error" },
                            output: Some(shown(&masked)),
                        });
                        parts.push(Part::ToolResult {
                            id: call.id.clone(),
                            content: masked,
                            is_error: !ok,
                        });
                    }
                    k @ (Kind::Write | Kind::Danger) => {
                        let card = self.id("c");
                        (self.emit)(Event::Card {
                            id: card.clone(),
                            name: call.name.clone(),
                            label: label(&titles, &call),
                            reason: short(&reason, 400),
                            args: mask_value(&call.input),
                            danger: k == Kind::Danger,
                        });
                        waiting.push(Pending {
                            card,
                            call,
                            decision: None,
                        });
                    }
                }
            }
            if !waiting.is_empty() {
                let mut st = self.state.lock().unwrap();
                st.results = parts;
                st.pending = waiting;
                st.running = false;
                return;
            }
            self.state.lock().unwrap().messages.push(ChatMessage {
                role: Role::User,
                parts,
            });
            if self.cancel.load(Ordering::Relaxed) {
                return self.finish(Some("cancelado".into()));
            }
        }
        self.finish(Some(format!(
            "parei depois de {MAX_STEPS} voltas; peça para continuar se quiser"
        )));
    }

    fn finish(&self, error: Option<String>) {
        self.state.lock().unwrap().running = false;
        if let Some(message) = error {
            (self.emit)(Event::Error { message });
        }
        (self.emit)(Event::Done);
    }

    async fn execute(&self, call: &ToolCall) -> (bool, String) {
        match crate::tools::call(&self.session, &call.name, call.input.clone()).await {
            Ok(v) => (
                true,
                serde_json::to_string_pretty(&v).unwrap_or_else(|_| v.to_string()),
            ),
            Err(crate::tools::CallError::Unknown) => {
                (false, format!("ferramenta desconhecida: {}", call.name))
            }
            Err(crate::tools::CallError::Failed(e)) => (false, e),
        }
    }

    /// Contexto mandado na primeira mensagem da conversa.
    fn context(&self) -> String {
        let Some(info) = self.session.info() else {
            return "<contexto>Nenhum workspace aberto.</contexto>\n\n".into();
        };
        let env = self
            .session
            .active_environment()
            .unwrap_or_else(|| "nenhum".into());
        let envs = self.session.environments().unwrap_or_default().join(", ");
        format!(
            "<contexto>\nWorkspace: {}\nAmbiente ativo: {env}\nAmbientes: {envs}\n</contexto>\n\n",
            info.name
        )
    }

    /// Mascara segredos e corta no limite de tamanho.
    fn mask(&self, text: &str, max_kb: usize) -> String {
        let secrets = self.secret_values();
        let t = redact::mask_values(text, &secrets);
        let t = redact::mask_headers(&t);
        let t = redact::redact(&self.scanner, "", &t).text;
        raven_ai::cap(&t, max_kb.max(4)).0
    }

    /// Valores das variáveis secretas de todos os ambientes.
    fn secret_values(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for name in self.session.environments().unwrap_or_default() {
            if let Ok(env) = self.session.read_environment(&name) {
                for v in env.variables {
                    if v.secret && v.value.len() >= 4 {
                        out.push((v.key, v.value));
                    }
                }
            }
        }
        out
    }
}

/// Ferramentas oferecidas ao modelo (as do MCP, menos as escondidas) e os títulos.
fn tools_for(provider: &Provider) -> (Vec<Tool>, HashMap<String, String>) {
    let mut titles = HashMap::new();
    let mut tools = Vec::new();
    for t in crate::tools::list() {
        let name = t["name"].as_str().unwrap_or_default().to_string();
        titles.insert(
            name.clone(),
            t["title"].as_str().unwrap_or(&name).to_string(),
        );
        if kind(&name, &Value::Null) == Kind::Hidden {
            continue;
        }
        tools.push(Tool {
            name,
            description: t["description"].as_str().unwrap_or_default().into(),
            schema: t["inputSchema"].clone(),
        });
    }
    if !provider.supports_tools() {
        tools.clear();
    }
    (tools, titles)
}

fn system_prompt(lang: &str, workspace: Option<String>) -> String {
    let lang = if lang == "en" {
        "English"
    } else {
        "português do Brasil"
    };
    let ws = workspace.map_or_else(
        || "nenhum workspace aberto".into(),
        |w| format!("o workspace \"{w}\""),
    );
    format!(
        "Você é o assistente do Raven, um cliente de API para desktop (como Postman e Insomnia), \
trabalhando com {ws}. As collections são arquivos YAML; ambientes guardam variáveis ({{{{nome}}}}), \
algumas secretas. Responda em {lang}, curto e direto, em Markdown.\n\n\
- Use as ferramentas de leitura à vontade para entender collections, requisições, ambientes, histórico e docs antes de responder.\n\
- Para mudar algo (criar, editar, mover ou apagar requisições e pastas, mexer em ambientes, enviar requisições, rodar collections, salvar exemplos, ligar mock ou monitor) use a ferramenta certa. O usuário aprova cada mudança antes; antes de chamar, diga em uma frase o que vai fazer e por quê.\n\
- Uma mudança por vez quando uma depende da outra. Se o usuário recusar, não insista.\n\
- Valores secretos aparecem mascarados ([segredo mascarado…]). Nunca peça nem invente segredos: use {{{{variaveis}}}} nas requisições.\n\
- Testes ficam no script post da requisição (test(\"nome\", () => expect(res.status).toBe(200))). Variáveis capturadas usam vars.set.\n\
- Não invente endpoints: quando faltar informação, pergunte."
    )
}

fn short(text: &str, max: usize) -> String {
    let t = text.trim();
    if t.chars().count() <= max {
        return t.into();
    }
    let mut s: String = t.chars().take(max).collect();
    s.push('…');
    s
}

fn shown(text: &str) -> String {
    short(text, SHOWN_MAX)
}

/// Argumentos mostrados no cartão: campos com cara de segredo viram ••••.
fn mask_value(v: &Value) -> Value {
    match v {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| {
                    let lower = k.to_lowercase();
                    let secret = [
                        "token",
                        "password",
                        "secret",
                        "authorization",
                        "api_key",
                        "apikey",
                    ]
                    .iter()
                    .any(|s| lower.contains(s));
                    let v = if secret
                        && v.as_str()
                            .is_some_and(|s| !s.is_empty() && !s.starts_with("{{"))
                    {
                        json!("••••••")
                    } else {
                        mask_value(v)
                    };
                    (k.clone(), v)
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(mask_value).collect()),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifica_ferramentas() {
        assert_eq!(kind("list_collections", &Value::Null), Kind::Read);
        assert_eq!(kind("git", &json!({"action": "status"})), Kind::Read);
        assert_eq!(kind("git", &json!({"action": "commit"})), Kind::Write);
        assert_eq!(kind("create_request", &Value::Null), Kind::Write);
        assert_eq!(kind("send_request", &Value::Null), Kind::Write);
        assert_eq!(kind("delete_item", &Value::Null), Kind::Danger);
        assert_eq!(kind("open_workspace", &Value::Null), Kind::Hidden);
    }

    #[test]
    fn argumentos_com_segredo_mascarados() {
        let v = mask_value(
            &json!({"auth": {"type": "bearer", "token": "abc123"}, "x": {"password": "{{senha}}"}}),
        );
        assert_eq!(v["auth"]["token"], "••••••");
        assert_eq!(v["x"]["password"], "{{senha}}");
    }

    #[test]
    fn ponto_de_restauracao_volta_arquivos() {
        let dir = std::env::temp_dir().join(format!("raven-snap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("collections/a")).unwrap();
        std::fs::write(dir.join("collections/a/x.yaml"), "1").unwrap();
        let snap = Snapshot::take(&dir);
        std::fs::write(dir.join("collections/a/x.yaml"), "2").unwrap();
        std::fs::create_dir_all(dir.join("collections/b")).unwrap();
        std::fs::write(dir.join("collections/b/novo.yaml"), "n").unwrap();
        snap.restore().unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("collections/a/x.yaml")).unwrap(),
            "1"
        );
        assert!(!dir.join("collections/b").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
