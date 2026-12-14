//! Casca do app: expõe a Session do raven-core para a tela por commands,
//! repassa os eventos da Session para a tela e cuida do servidor MCP.

mod accent;
mod cloud;
mod settings;
mod update;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use raven_core::mock::MockStatus;
use raven_core::monitor::{MonitorConfig, MonitorResult, MonitorState};
use raven_core::postman::ImportReport;
use raven_core::webhook::{WebhookEvent, WebhookStatus};
use raven_core::workspace::Node;
use raven_core::{
    Environment, Event, Example, FolderConfig, Request, RunReport, SendOutcome, Session,
    WorkspaceInfo,
};
use raven_mcp::McpServer;
use serde::{Deserialize, Serialize};
use settings::Settings;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

type CmdResult<T> = Result<T, String>;

/// Cor de destaque do sistema (`#rrggbb`), se houver.
#[tauri::command]
async fn system_accent() -> Option<String> {
    tauri::async_runtime::spawn_blocking(accent::hex)
        .await
        .ok()
        .flatten()
}

/// Um menu da barra de menus: título e itens (`id` vazio = separador).
#[derive(Deserialize)]
struct MenuSpec {
    label: String,
    items: Vec<MenuItemSpec>,
}

#[derive(Deserialize)]
struct MenuItemSpec {
    #[serde(default)]
    id: String,
    #[serde(default)]
    label: String,
    #[serde(default = "yes")]
    enabled: bool,
}

fn yes() -> bool {
    true
}

/// Monta a barra de menus nativa a partir da tela (no idioma dela). Clicar num item
/// emite o evento "menu" com o id; os atalhos continuam com a tela, sem acelerador
/// nativo, para valer a troca de teclas dos Ajustes.
#[tauri::command]
fn set_menu(
    app: tauri::AppHandle,
    menus: Vec<MenuSpec>,
    visible: bool,
    dark: bool,
) -> Result<(), String> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
    let menu = Menu::new(&app).map_err(err)?;
    for m in &menus {
        let sub = Submenu::new(&app, &m.label, true).map_err(err)?;
        for it in &m.items {
            if it.id.is_empty() {
                sub.append(&PredefinedMenuItem::separator(&app).map_err(err)?)
                    .map_err(err)?;
            } else {
                let item = MenuItem::with_id(&app, &it.id, &it.label, it.enabled, None::<&str>)
                    .map_err(err)?;
                sub.append(&item).map_err(err)?;
            }
        }
        menu.append(&sub).map_err(err)?;
    }
    // A janela (barra de título e menus nativos) acompanha o tema do Raven.
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_theme(Some(if dark {
            tauri::Theme::Dark
        } else {
            tauri::Theme::Light
        }));
    }
    #[cfg(target_os = "macos")]
    {
        let _ = visible;
        app.set_menu(menu).map_err(err)?;
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(w) = app.get_webview_window("main") {
        w.set_menu(menu).map_err(err)?;
        if visible {
            w.show_menu().map_err(err)?;
        } else {
            w.hide_menu().map_err(err)?;
        }
    }
    Ok(())
}

/// Abre o site do Raven no navegador.
#[tauri::command]
fn open_site() {
    cloud::open_browser("https://herlondf.github.io/raven/");
}

#[tauri::command]
fn quit(app: tauri::AppHandle) {
    app.exit(0);
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

struct AppState {
    session: Arc<Session>,
    settings: Mutex<Settings>,
    settings_path: PathBuf,
    mcp: tokio::sync::Mutex<Option<McpServer>>,
    mcp_token: Mutex<String>,
    mcp_file: PathBuf,
    assistant: Arc<raven_mcp::assistant::Assistant>,
    /// Envios em andamento, pelo ticket que a tela mandou (para cancelar).
    inflight: Mutex<std::collections::HashMap<String, Arc<tokio::sync::Notify>>>,
}

#[derive(Serialize)]
struct McpInfo {
    enabled: bool,
    running: bool,
    port: u16,
    url: Option<String>,
    token: String,
    error: Option<String>,
}

#[derive(Serialize)]
struct AppSnapshot {
    workspace: Option<WorkspaceInfo>,
    recent: Vec<PathBuf>,
    recording: bool,
    mcp: McpInfo,
    /// Idioma do sistema pelas variáveis de ambiente (RAVEN_LANG, LC_ALL, LANG…), quando
    /// houver: no Linux o WebView nem sempre segue o LANG.
    system_lang: Option<String>,
    /// RAVEN_NO_SETUP=1 (testes): o assistente de primeira execução não abre sozinho.
    setup_disabled: bool,
}

impl AppState {
    fn save_settings(&self) {
        let s = self.settings.lock().unwrap().clone();
        if let Err(e) = s.save(&self.settings_path) {
            eprintln!("raven: não foi possível salvar as configurações: {e}");
        }
    }

    async fn mcp_info(&self, error: Option<String>) -> McpInfo {
        let (enabled, port) = {
            let s = self.settings.lock().unwrap();
            (s.mcp_enabled, s.mcp_port)
        };
        let mcp = self.mcp.lock().await;
        McpInfo {
            enabled,
            running: mcp.is_some(),
            port: mcp.as_ref().map(|m| m.port).unwrap_or(port),
            url: mcp.as_ref().map(|m| m.url()),
            token: self.mcp_token.lock().unwrap().clone(),
            error,
        }
    }

    /// Liga ou desliga o MCP conforme as configurações. Grava `mcp.json`
    /// (url e token, só para o usuário) para scripts de gravação acharem.
    async fn apply_mcp(&self) -> McpInfo {
        let (enabled, port) = {
            let s = self.settings.lock().unwrap();
            (s.mcp_enabled, s.mcp_port)
        };
        let mut guard = self.mcp.lock().await;
        if let Some(old) = guard.take() {
            old.stop();
        }
        let _ = std::fs::remove_file(&self.mcp_file);
        let mut error = None;
        if enabled {
            let token = self.mcp_token.lock().unwrap().clone();
            match McpServer::start(self.session.clone(), port, token.clone()).await {
                Ok(server) => {
                    let info = serde_json::json!({ "url": server.url(), "token": token });
                    if let Err(e) = settings::write_private(&self.mcp_file, &info.to_string()) {
                        eprintln!(
                            "raven: não foi possível gravar {}: {e}",
                            self.mcp_file.display()
                        );
                    }
                    *guard = Some(server);
                }
                Err(e) => error = Some(format!("não foi possível usar a porta {port}: {e}")),
            }
        }
        drop(guard);
        self.mcp_info(error).await
    }

    fn remember_workspace(&self, root: &std::path::Path) {
        self.settings.lock().unwrap().remember(root);
        self.save_settings();
    }
}

// ---------- app ----------

#[tauri::command]
async fn app_state(state: State<'_, AppState>) -> CmdResult<AppSnapshot> {
    // Pasta apagada ou que deixou de ser workspace sai da lista.
    let recent: Vec<PathBuf> = state
        .settings
        .lock()
        .unwrap()
        .recent
        .iter()
        .filter(|p| p.join("raven.yaml").is_file())
        .cloned()
        .collect();
    Ok(AppSnapshot {
        workspace: state.session.info(),
        recent,
        recording: state.session.recording(),
        mcp: state.mcp_info(None).await,
        system_lang: ["RAVEN_LANG", "LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|k| std::env::var(k).ok())
            .find(|v| !v.is_empty() && v != "C" && v != "POSIX")
            .map(|v| v.to_lowercase()),
        setup_disabled: std::env::var("RAVEN_NO_SETUP").is_ok_and(|v| v == "1"),
    })
}

#[tauri::command]
async fn set_mcp(
    state: State<'_, AppState>,
    enabled: bool,
    port: u16,
    new_token: bool,
) -> CmdResult<McpInfo> {
    {
        let mut s = state.settings.lock().unwrap();
        s.mcp_enabled = enabled;
        s.mcp_port = port;
    }
    state.save_settings();
    if new_token {
        *state.mcp_token.lock().unwrap() = raven_mcp::new_token();
    }
    Ok(state.apply_mcp().await)
}

#[tauri::command]
fn set_recording(state: State<'_, AppState>, enabled: bool) {
    state.session.set_recording(enabled);
}

// ---------- IA ----------

#[tauri::command]
fn ai_settings(state: State<'_, AppState>) -> raven_ai::settings::AiSettings {
    state.settings.lock().unwrap().ai.clone()
}

#[tauri::command]
fn save_ai_settings(state: State<'_, AppState>, settings: raven_ai::settings::AiSettings) {
    state.settings.lock().unwrap().ai = settings;
    state.save_settings();
}

#[derive(Serialize)]
struct AiTestResult {
    models: Vec<String>,
    destination: String,
}

/// Lista os modelos (ou acha o programa da CLI). Não manda nada do workspace.
#[tauri::command]
async fn ai_test(settings: raven_ai::settings::AiSettings) -> CmdResult<AiTestResult> {
    let provider = settings.provider(true).map_err(err)?;
    let destination = raven_ai::settings::destination_label(&provider.destination());
    let models = tokio::task::spawn_blocking(move || raven_ai::test(&provider))
        .await
        .map_err(err)?
        .map_err(err)?;
    let models = match models {
        raven_ai::Check::Models(m) => m,
        raven_ai::Check::Program(_) => Vec::new(),
    };
    Ok(AiTestResult {
        models,
        destination,
    })
}

fn assistant_setup(state: &AppState, lang: &str) -> CmdResult<raven_mcp::assistant::Setup> {
    let ai = state.settings.lock().unwrap().ai.clone();
    if !ai.enabled {
        return Err("a IA está desligada (Ajustes > Inteligência artificial)".into());
    }
    Ok(raven_mcp::assistant::Setup {
        provider: ai.provider(false).map_err(err)?,
        lang: lang.into(),
        max_kb: ai.max_kb.clamp(4, 2048),
    })
}

/// Anexos da tela (requisição aberta e a última resposta) em texto para o modelo.
fn attachments(attach: &serde_json::Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(r) = attach.get("request") {
        let path = r
            .get("path")
            .and_then(|p| p.as_str())
            .unwrap_or("(sem salvar)");
        let body =
            serde_json::to_string_pretty(r.get("request").unwrap_or(&serde_json::Value::Null))
                .unwrap_or_default();
        out.push((format!("requisição {path}"), body));
    }
    if let Some(o) = attach.get("response") {
        let mut text = String::new();
        if let Some(e) = o.get("error").and_then(|e| e.as_str()) {
            text.push_str(&format!("Erro: {e}\n"));
        }
        if let Some(r) = o.get("response").filter(|r| !r.is_null()) {
            text.push_str(&format!(
                "HTTP {} {} ({} ms)\n",
                r["status"],
                r["status_text"].as_str().unwrap_or(""),
                r["elapsed_ms"]
            ));
            for h in r["headers"].as_array().into_iter().flatten() {
                text.push_str(&format!(
                    "{}: {}\n",
                    h["name"].as_str().unwrap_or(""),
                    h["value"].as_str().unwrap_or("")
                ));
            }
            text.push('\n');
            if r.get("body_base64").is_some_and(|b| !b.is_null()) {
                text.push_str("(corpo binário, não incluído)");
            } else {
                text.push_str(r["body"].as_str().unwrap_or(""));
            }
        }
        for t in o["tests"].as_array().into_iter().flatten() {
            text.push_str(&format!(
                "\nteste {}: {}",
                t["name"].as_str().unwrap_or(""),
                if t["passed"].as_bool() == Some(true) {
                    "passou"
                } else {
                    "falhou"
                }
            ));
        }
        out.push(("última resposta".into(), text));
    }
    out
}

#[tauri::command]
async fn assistant_send(
    state: State<'_, AppState>,
    text: String,
    attach: serde_json::Value,
    lang: String,
) -> CmdResult<()> {
    let setup = assistant_setup(&state, &lang)?;
    let assistant = state.assistant.clone();
    let files = attachments(&attach);
    tauri::async_runtime::spawn(async move { assistant.send(setup, text, files).await });
    Ok(())
}

#[tauri::command]
async fn assistant_decide(
    state: State<'_, AppState>,
    id: String,
    approve: bool,
    lang: String,
) -> CmdResult<()> {
    let setup = assistant_setup(&state, &lang)?;
    let assistant = state.assistant.clone();
    tauri::async_runtime::spawn(async move { assistant.decide(setup, &id, approve).await });
    Ok(())
}

#[tauri::command]
fn suggestions(state: State<'_, AppState>) -> CmdResult<Vec<raven_core::suggest::Suggestion>> {
    state.session.suggestions().map_err(err)
}

#[tauri::command]
fn assistant_undo(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.assistant.undo(&id)
}

#[tauri::command]
fn assistant_cancel(state: State<'_, AppState>) {
    state.assistant.cancel();
}

#[tauri::command]
fn assistant_reset(state: State<'_, AppState>) {
    state.assistant.reset();
}

// ---------- workspace ----------

#[tauri::command]
async fn open_workspace(state: State<'_, AppState>, path: PathBuf) -> CmdResult<WorkspaceInfo> {
    // Os recentes são atualizados no evento WorkspaceOpened (ver `setup`).
    state.session.open_workspace(&path).map_err(err)
}

#[tauri::command]
async fn create_workspace(
    state: State<'_, AppState>,
    path: PathBuf,
    name: String,
) -> CmdResult<WorkspaceInfo> {
    std::fs::create_dir_all(&path).map_err(err)?;
    state.session.create_workspace(&path, &name).map_err(err)
}

// ---------- pasta do Raven ----------

#[derive(Serialize)]
struct HomeInfo {
    path: PathBuf,
    default: bool,
    workspaces: Vec<raven_core::home::HomeWorkspace>,
}

#[tauri::command]
fn raven_home(state: State<'_, AppState>) -> HomeInfo {
    let (path, default) = {
        let s = state.settings.lock().unwrap();
        (s.home(), s.home.is_none())
    };
    HomeInfo {
        workspaces: raven_core::home::workspaces(&path),
        path,
        default,
    }
}

/// Troca a pasta do Raven (`None` volta para ~/Raven).
#[tauri::command]
fn set_raven_home(state: State<'_, AppState>, path: Option<PathBuf>) -> HomeInfo {
    state.settings.lock().unwrap().home = path;
    state.save_settings();
    raven_home(state)
}

/// Cria o workspace `name` dentro da pasta do Raven e abre.
#[tauri::command]
async fn new_workspace(state: State<'_, AppState>, name: String) -> CmdResult<WorkspaceInfo> {
    let home = state.settings.lock().unwrap().home();
    let ws = raven_core::home::create(&home, &name).map_err(err)?;
    state.session.open_workspace(&ws.root).map_err(err)
}

#[tauri::command]
fn is_postman_export(path: PathBuf) -> bool {
    raven_core::import::is_postman_export(&path)
}

/// Exportação completa do Postman: um workspace por workspace do Postman, na pasta
/// do Raven. Abre o maior.
#[tauri::command]
async fn import_postman_export(
    state: State<'_, AppState>,
    path: PathBuf,
) -> CmdResult<Vec<raven_core::import::ImportedWorkspace>> {
    let home = state.settings.lock().unwrap().home();
    let out = tauri::async_runtime::spawn_blocking(move || {
        raven_core::import::import_postman_export(&home, &path)
    })
    .await
    .map_err(err)?
    .map_err(err)?;
    for w in out.iter().rev() {
        state.remember_workspace(&w.path);
    }
    if let Some(first) = out.first() {
        state.session.open_workspace(&first.path).map_err(err)?;
    }
    Ok(out)
}

#[tauri::command]
fn close_workspace(state: State<'_, AppState>) {
    state.session.close_workspace();
    state.settings.lock().unwrap().last_workspace = None;
    state.save_settings();
}

#[tauri::command]
fn forget_workspace(state: State<'_, AppState>, path: PathBuf) -> Vec<PathBuf> {
    let recent = {
        let mut s = state.settings.lock().unwrap();
        s.recent.retain(|p| p != &path);
        s.recent.clone()
    };
    state.save_settings();
    recent
}

#[tauri::command]
fn tree(state: State<'_, AppState>) -> CmdResult<Vec<Node>> {
    state.session.tree().map_err(err)
}

#[tauri::command]
fn read_request(state: State<'_, AppState>, path: String) -> CmdResult<Request> {
    state.session.read_request(&path).map_err(err)
}

#[tauri::command]
fn save_request(state: State<'_, AppState>, path: String, request: Request) -> CmdResult<()> {
    state.session.save_request(&path, &request).map_err(err)
}

#[tauri::command]
fn create_request(
    state: State<'_, AppState>,
    folder: String,
    request: Request,
) -> CmdResult<String> {
    state.session.create_request(&folder, &request).map_err(err)
}

#[tauri::command]
fn create_folder(state: State<'_, AppState>, parent: String, name: String) -> CmdResult<String> {
    state.session.create_folder(&parent, &name).map_err(err)
}

#[tauri::command]
fn rename_item(state: State<'_, AppState>, path: String, name: String) -> CmdResult<String> {
    state.session.rename(&path, &name).map_err(err)
}

#[tauri::command]
fn delete_item(state: State<'_, AppState>, path: String) -> CmdResult<String> {
    state.session.delete(&path).map_err(err)
}

#[tauri::command]
fn variables(
    state: State<'_, AppState>,
    path: Option<String>,
) -> CmdResult<Vec<raven_core::VarInfo>> {
    state.session.variables(path.as_deref()).map_err(err)
}

#[tauri::command]
fn restore_item(state: State<'_, AppState>, trash_id: String) -> CmdResult<String> {
    state.session.restore(&trash_id).map_err(err)
}

#[tauri::command]
fn move_item(state: State<'_, AppState>, path: String, folder: String) -> CmdResult<String> {
    state.session.move_item(&path, &folder).map_err(err)
}

#[tauri::command]
fn duplicate_item(state: State<'_, AppState>, path: String) -> CmdResult<String> {
    state.session.duplicate(&path).map_err(err)
}

#[tauri::command]
fn folder_config(state: State<'_, AppState>, path: String) -> CmdResult<FolderConfig> {
    state.session.folder_config(&path).map_err(err)
}

#[tauri::command]
fn save_folder_config(
    state: State<'_, AppState>,
    path: String,
    config: FolderConfig,
) -> CmdResult<()> {
    state
        .session
        .save_folder_config(&path, &config)
        .map_err(err)
}

#[tauri::command]
fn import_postman(
    state: State<'_, AppState>,
    file: PathBuf,
    into: String,
) -> CmdResult<ImportReport> {
    state.session.import_postman(&file, &into).map_err(err)
}

/// Importa Postman, OpenAPI/Swagger, Insomnia, HAR ou a pasta do Bruno.
#[tauri::command]
fn import_file(state: State<'_, AppState>, file: PathBuf, into: String) -> CmdResult<ImportReport> {
    state.session.import_file(&file, &into).map_err(err)
}

/// Grava o OpenAPI (YAML) da pasta; devolve os avisos.
#[tauri::command]
fn export_openapi(
    state: State<'_, AppState>,
    target: String,
    file: PathBuf,
) -> CmdResult<Vec<String>> {
    let (yaml, warnings) = state.session.export_openapi(&target).map_err(err)?;
    std::fs::write(&file, yaml).map_err(|e| e.to_string())?;
    Ok(warnings)
}

#[tauri::command]
fn save_example(state: State<'_, AppState>, path: String, example: Example) -> CmdResult<Request> {
    state.session.save_example(&path, example).map_err(err)
}

// ---------- ambientes ----------

#[tauri::command]
fn list_environments(state: State<'_, AppState>) -> CmdResult<Vec<String>> {
    state.session.environments().map_err(err)
}

#[tauri::command]
fn read_environment(state: State<'_, AppState>, name: String) -> CmdResult<Environment> {
    state.session.read_environment(&name).map_err(err)
}

#[tauri::command]
fn save_environment(state: State<'_, AppState>, environment: Environment) -> CmdResult<()> {
    state.session.save_environment(&environment).map_err(err)
}

#[tauri::command]
fn delete_environment(state: State<'_, AppState>, name: String) -> CmdResult<()> {
    state.session.delete_environment(&name).map_err(err)
}

#[tauri::command]
fn set_active_environment(state: State<'_, AppState>, name: Option<String>) -> CmdResult<()> {
    state
        .session
        .set_active_environment(name.as_deref())
        .map_err(err)
}

// ---------- disparo ----------

#[tauri::command]
async fn send_request(
    state: State<'_, AppState>,
    path: Option<String>,
    request: Request,
    ticket: Option<String>,
) -> CmdResult<SendOutcome> {
    let Some(ticket) = ticket else {
        return Ok(state.session.send(path.as_deref(), request).await);
    };
    let cancel = Arc::new(tokio::sync::Notify::new());
    state
        .inflight
        .lock()
        .unwrap()
        .insert(ticket.clone(), cancel.clone());
    let r = tokio::select! {
        o = state.session.send(path.as_deref(), request) => Ok(o),
        _ = cancel.notified() => Err("cancelada".to_string()),
    };
    state.inflight.lock().unwrap().remove(&ticket);
    r
}

#[tauri::command]
fn cookies(state: State<'_, AppState>) -> Vec<raven_core::cookies::Cookie> {
    state.session.cookies()
}

#[tauri::command]
fn delete_cookies(
    state: State<'_, AppState>,
    domain: Option<String>,
    name: Option<String>,
) -> usize {
    state
        .session
        .delete_cookies(domain.as_deref(), name.as_deref())
}

#[tauri::command]
fn network_config(state: State<'_, AppState>) -> CmdResult<raven_core::workspace::NetworkConfig> {
    Ok(state.session.workspace().map_err(err)?.config.network)
}

#[tauri::command]
fn set_network_config(
    state: State<'_, AppState>,
    network: raven_core::workspace::NetworkConfig,
) -> CmdResult<()> {
    state.session.set_network(network).map_err(err)
}

/// Comando curl para requisição (não salva).
#[tauri::command]
fn parse_curl(curl: String) -> CmdResult<Request> {
    raven_core::curl::parse(&curl).map_err(err)
}

// ---------- documentação ----------

#[derive(serde::Serialize)]
struct DocsPage {
    title: String,
    html: String,
    toc: Vec<raven_core::docs::TocItem>,
}

#[tauri::command]
fn render_markdown(text: String) -> String {
    raven_core::docs::to_html(&text)
}

#[tauri::command]
fn docs_page(state: State<'_, AppState>, target: String) -> CmdResult<DocsPage> {
    let g = state.session.docs(&target).map_err(err)?;
    Ok(DocsPage {
        html: raven_core::docs::to_html(&g.markdown),
        title: g.title,
        toc: g.toc,
    })
}

#[tauri::command]
fn export_docs(state: State<'_, AppState>, target: String, file: String) -> CmdResult<()> {
    state
        .session
        .export_docs(&target, std::path::Path::new(&file))
        .map_err(err)
}

// ---------- git ----------

#[tauri::command]
async fn git_status(state: State<'_, AppState>) -> CmdResult<raven_core::git::Status> {
    // O git pode demorar em repositórios grandes: fora da thread da tela.
    let s = state.session.clone();
    tauri::async_runtime::spawn_blocking(move || s.git_status())
        .await
        .map_err(|e| e.to_string())?
        .map_err(err)
}

#[tauri::command]
fn git_diff(state: State<'_, AppState>, file: String) -> CmdResult<Vec<raven_core::diff::Line>> {
    state.session.git_diff(&file).map_err(err)
}

#[tauri::command]
fn git_commit(
    state: State<'_, AppState>,
    message: String,
    files: Vec<String>,
) -> CmdResult<String> {
    state.session.git_commit(&message, &files).map_err(err)
}

#[tauri::command]
fn git_init(state: State<'_, AppState>) -> CmdResult<()> {
    state.session.git_init().map_err(err)
}

// ---------- comparar respostas ----------

#[tauri::command]
fn compare_history(
    state: State<'_, AppState>,
    a: i64,
    b: i64,
    sort_keys: bool,
) -> CmdResult<raven_core::diff::Comparison> {
    state.session.compare_history(a, b, sort_keys).map_err(err)
}

#[tauri::command]
async fn compare_environments(
    state: State<'_, AppState>,
    path: Option<String>,
    request: Request,
    env_a: String,
    env_b: String,
    sort_keys: bool,
) -> CmdResult<raven_core::diff::Comparison> {
    state
        .session
        .compare_environments(path.as_deref(), request, &env_a, &env_b, sort_keys)
        .await
        .map_err(err)
}

// ---------- WebSocket e SSE ----------

#[tauri::command]
async fn stream_open(
    state: State<'_, AppState>,
    path: Option<String>,
    request: Request,
) -> CmdResult<raven_core::stream::Info> {
    state
        .session
        .stream_open(path.as_deref(), request)
        .await
        .map_err(err)
}

#[tauri::command]
fn stream_send(state: State<'_, AppState>, id: String, text: String) -> CmdResult<String> {
    state.session.stream_send(&id, &text).map_err(err)
}

#[tauri::command]
fn stream_close(state: State<'_, AppState>, id: String) -> bool {
    state.session.stream_close(&id)
}

#[tauri::command]
fn stream_messages(
    state: State<'_, AppState>,
    id: String,
    after: u64,
) -> CmdResult<Vec<raven_core::stream::Message>> {
    state.session.stream_messages(&id, after).map_err(err)
}

#[tauri::command]
fn streams(state: State<'_, AppState>) -> Vec<raven_core::stream::Info> {
    state.session.streams()
}

/// Introspecção GraphQL: devolve o `data` (com `__schema`).
#[tauri::command]
async fn graphql_schema(
    state: State<'_, AppState>,
    path: Option<String>,
    request: Request,
) -> CmdResult<serde_json::Value> {
    state
        .session
        .graphql_schema(path.as_deref(), request)
        .await
        .map_err(err)
}

/// Código que faz a requisição, com ambiente, pasta e auth.
#[tauri::command]
async fn generate_code(
    state: State<'_, AppState>,
    path: Option<String>,
    request: Request,
    lang: String,
) -> CmdResult<String> {
    state
        .session
        .generate_code(path.as_deref(), request, &lang)
        .await
        .map_err(err)
}

/// Auth que a requisição herdaria das pastas: `{ auth, from }` ou null.
#[tauri::command]
fn inherited_auth(
    state: State<'_, AppState>,
    path: String,
) -> CmdResult<Option<serde_json::Value>> {
    let a = state.session.inherited_auth(&path).map_err(err)?;
    Ok(a.map(|(auth, from)| serde_json::json!({ "auth": auth, "from": from })))
}

#[tauri::command]
fn clear_oauth_tokens(state: State<'_, AppState>) {
    state.session.clear_oauth_tokens();
}

/// Grava a resposta num arquivo escolhido pela pessoa: texto, ou os bytes
/// originais (base64) quando o corpo não é texto.
#[tauri::command]
fn save_file(path: String, text: Option<String>, base64: Option<String>) -> CmdResult<()> {
    let bytes = match (text, base64) {
        (_, Some(b)) => decode_base64(&b).ok_or("base64 inválido")?,
        (Some(t), None) => t.into_bytes(),
        (None, None) => Vec::new(),
    };
    std::fs::write(&path, bytes).map_err(|e| format!("{path}: {e}"))
}

fn decode_base64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let clean: Vec<u8> = s.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for chunk in clean.chunks(4) {
        let pad = chunk.iter().filter(|&&c| c == b'=').count();
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= if c == b'=' { 0 } else { val(c)? } << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Some(out)
}

/// Interrompe um envio em andamento (ver `send_request`).
#[tauri::command]
fn cancel_request(state: State<'_, AppState>, ticket: String) {
    if let Some(n) = state.inflight.lock().unwrap().remove(&ticket) {
        n.notify_one();
    }
}

#[tauri::command]
async fn run_collection(
    state: State<'_, AppState>,
    target: String,
    environment: Option<String>,
    options: Option<raven_core::RunOptions>,
    data_file: Option<String>,
) -> CmdResult<RunReport> {
    let mut opts = options.unwrap_or_default();
    opts.environment = environment;
    if let Some(f) = data_file.filter(|f| !f.is_empty()) {
        opts.data = raven_core::data::load(std::path::Path::new(&f)).map_err(err)?;
    }
    state.session.run_with(&target, &opts).await.map_err(err)
}

/// Lê um CSV/JSON de dados e devolve as linhas (para mostrar antes de rodar).
#[tauri::command]
fn load_run_data(path: String) -> CmdResult<Vec<std::collections::HashMap<String, String>>> {
    raven_core::data::load(std::path::Path::new(&path)).map_err(err)
}

#[tauri::command]
fn export_run(state: State<'_, AppState>, path: String, format: String) -> CmdResult<()> {
    state
        .session
        .export_run(std::path::Path::new(&path), &format)
        .map_err(err)
}

// ---------- mock, webhook, monitors ----------

#[tauri::command]
fn mock_status(state: State<'_, AppState>) -> CmdResult<MockStatus> {
    state.session.mock_status().map_err(err)
}

#[tauri::command]
async fn start_mock(state: State<'_, AppState>, port: Option<u16>) -> CmdResult<MockStatus> {
    state.session.start_mock(port).await.map_err(err)
}

#[tauri::command]
fn stop_mock(state: State<'_, AppState>) -> CmdResult<MockStatus> {
    state.session.stop_mock().map_err(err)
}

#[tauri::command]
fn webhook_status(state: State<'_, AppState>) -> WebhookStatus {
    state.session.webhook_status()
}

#[tauri::command]
async fn start_webhook(state: State<'_, AppState>, port: Option<u16>) -> CmdResult<WebhookStatus> {
    state.session.start_webhook(port).await.map_err(err)
}

#[tauri::command]
fn stop_webhook(state: State<'_, AppState>) -> WebhookStatus {
    state.session.stop_webhook()
}

#[tauri::command]
fn webhook_events(state: State<'_, AppState>) -> Vec<WebhookEvent> {
    state.session.webhook_events()
}

#[tauri::command]
fn clear_webhook_events(state: State<'_, AppState>) {
    state.session.clear_webhook_events()
}

#[tauri::command]
fn monitors(state: State<'_, AppState>) -> CmdResult<Vec<MonitorState>> {
    state.session.monitors().map_err(err)
}

#[tauri::command]
async fn save_monitor(
    state: State<'_, AppState>,
    config: MonitorConfig,
) -> CmdResult<Vec<MonitorState>> {
    state.session.save_monitor(config).map_err(err)?;
    state.session.monitors().map_err(err)
}

#[tauri::command]
async fn delete_monitor(state: State<'_, AppState>, name: String) -> CmdResult<Vec<MonitorState>> {
    state.session.delete_monitor(&name).map_err(err)?;
    state.session.monitors().map_err(err)
}

#[tauri::command]
async fn run_monitor(state: State<'_, AppState>, name: String) -> CmdResult<MonitorResult> {
    state.session.run_monitor(&name).await.map_err(err)
}

// ---------- histórico ----------

#[tauri::command]
fn history(
    state: State<'_, AppState>,
    limit: usize,
) -> CmdResult<Vec<raven_core::history::HistoryEntry>> {
    state.session.history(limit).map_err(err)
}

#[tauri::command]
fn history_item(state: State<'_, AppState>, id: i64) -> CmdResult<serde_json::Value> {
    state.session.history_item(id).map_err(err)
}

#[tauri::command]
fn clear_history(state: State<'_, AppState>) -> CmdResult<()> {
    state.session.clear_history().map_err(err)
}

fn notify_monitor(app: &AppHandle, result: &MonitorResult) {
    if result.passed {
        return;
    }
    let body = result
        .summary
        .clone()
        .unwrap_or_else(|| format!("{} requisições falharam", result.failed_requests));
    let _ = app
        .notification()
        .builder()
        .title(format!("Monitor \"{}\" falhou", result.monitor))
        .body(body)
        .show();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let recording = std::env::var("RAVEN_RECORDING").is_ok_and(|v| v == "1")
        || std::env::args().any(|a| a == "--recording");
    // Modo gravação no Windows: porta de debug do WebView2 para o Playwright
    // (chromium.connectOverCDP). Só neste modo; precisa ser antes da janela.
    #[cfg(windows)]
    if recording {
        let port = std::env::var("RAVEN_CDP_PORT").unwrap_or_else(|_| "9222".into());
        // SAFETY: ainda não existe outra thread neste ponto.
        unsafe {
            std::env::set_var(
                "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
                format!("--remote-debugging-port={port}"),
            )
        };
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .on_menu_event(|app, e| {
            let _ = app.emit("menu", e.id().0.clone());
        })
        .setup(move |app| {
            let config_dir = app.path().app_config_dir()?;
            let data_dir = app.path().app_data_dir()?;
            let settings_path = config_dir.join("settings.json");
            let mut settings = Settings::load(&settings_path);
            settings.apply_env();

            let session = Session::new();
            if let Err(e) = session.enable_history(&data_dir.join("history.sqlite")) {
                eprintln!("raven: histórico desligado: {e}");
            }
            if recording {
                session.set_recording(true);
            }
            let handle = app.handle().clone();
            let session_for_events = Arc::downgrade(&session);
            session.subscribe(Arc::new(move |event: &Event| {
                // Modo gravação: nada de notificação do sistema no vídeo.
                if let Event::MonitorResult { result } = event
                    && !session_for_events.upgrade().is_some_and(|s| s.recording())
                {
                    notify_monitor(&handle, result);
                }
                // Workspace aberto por qualquer caminho (tela, MCP, CLI) entra nos recentes.
                if let Event::WorkspaceOpened { info } = event
                    && let Some(state) = handle.try_state::<AppState>()
                {
                    state.remember_workspace(&info.root);
                }
                let _ = handle.emit("raven", event);
            }));

            let token = std::env::var("RAVEN_MCP_TOKEN")
                .ok()
                .filter(|t| !t.is_empty())
                .unwrap_or_else(raven_mcp::new_token);
            let workspace = std::env::var("RAVEN_WORKSPACE")
                .ok()
                .map(PathBuf::from)
                .or_else(|| settings.last_workspace.clone());

            app.manage(AppState {
                session: session.clone(),
                settings: Mutex::new(settings),
                settings_path,
                mcp: tokio::sync::Mutex::new(None),
                mcp_token: Mutex::new(token),
                mcp_file: config_dir.join("mcp.json"),
                assistant: {
                    let handle = app.handle().clone();
                    raven_mcp::assistant::Assistant::new(
                        session.clone(),
                        Arc::new(move |e| {
                            let _ = handle.emit("assistant", e);
                        }),
                    )
                },
                inflight: Mutex::new(Default::default()),
            });
            app.manage(cloud::Cloud::new(&config_dir));
            cloud::Cloud::start(app.handle().clone());

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                if let Some(ws) = workspace {
                    match state.session.open_workspace(&ws) {
                        Ok(info) => state.remember_workspace(&info.root),
                        Err(e) => {
                            eprintln!("raven: não foi possível reabrir {}: {e}", ws.display())
                        }
                    }
                }
                // Como o Postman: o Raven sempre abre num workspace. Sem um para reabrir,
                // o primeiro da pasta do Raven; com a pasta vazia, cria "Meu workspace".
                if state.session.info().is_none()
                    && std::env::var("RAVEN_NO_DEFAULT_WORKSPACE").ok().as_deref() != Some("1")
                {
                    let home = state.settings.lock().unwrap().home();
                    let root = match raven_core::home::workspaces(&home).first() {
                        Some(w) => Some(w.path.clone()),
                        None => raven_core::home::create(&home, "Meu workspace")
                            .map(|w| w.root)
                            .map_err(|e| eprintln!("raven: workspace padrão: {e}"))
                            .ok(),
                    };
                    if let Some(root) = root
                        && let Ok(info) = state.session.open_workspace(&root)
                    {
                        state.remember_workspace(&info.root);
                    }
                }
                let info = state.apply_mcp().await;
                if let Some(url) = &info.url {
                    eprintln!("raven: MCP em {url}");
                } else if let Some(e) = &info.error {
                    eprintln!("raven: MCP desligado: {e}");
                }
                let _ = handle.emit("raven-ready", ());
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_state,
            ai_settings,
            save_ai_settings,
            ai_test,
            assistant_send,
            assistant_decide,
            assistant_undo,
            assistant_cancel,
            assistant_reset,
            suggestions,
            system_accent,
            set_menu,
            quit,
            open_site,
            raven_home,
            set_raven_home,
            new_workspace,
            is_postman_export,
            import_postman_export,
            cloud::cloud_state,
            cloud::cloud_sign_in,
            cloud::cloud_cancel_sign_in,
            cloud::cloud_sign_out,
            cloud::cloud_sync_now,
            cloud::cloud_set_password,
            cloud::cloud_unlock,
            cloud::cloud_options,
            cloud::cloud_put_appearance,
            set_mcp,
            set_recording,
            open_workspace,
            create_workspace,
            close_workspace,
            forget_workspace,
            tree,
            read_request,
            save_request,
            create_request,
            create_folder,
            rename_item,
            delete_item,
            restore_item,
            cancel_request,
            save_file,
            inherited_auth,
            parse_curl,
            cookies,
            delete_cookies,
            network_config,
            set_network_config,
            generate_code,
            clear_oauth_tokens,
            variables,
            move_item,
            duplicate_item,
            folder_config,
            save_folder_config,
            import_postman,
            import_file,
            export_openapi,
            save_example,
            list_environments,
            read_environment,
            save_environment,
            delete_environment,
            set_active_environment,
            send_request,
            run_collection,
            load_run_data,
            graphql_schema,
            render_markdown,
            docs_page,
            export_docs,
            git_status,
            git_diff,
            git_commit,
            git_init,
            compare_history,
            compare_environments,
            stream_open,
            stream_send,
            stream_close,
            stream_messages,
            streams,
            export_run,
            mock_status,
            start_mock,
            stop_mock,
            webhook_status,
            start_webhook,
            stop_webhook,
            webhook_events,
            clear_webhook_events,
            monitors,
            save_monitor,
            delete_monitor,
            run_monitor,
            history,
            history_item,
            clear_history,
            update::check_update,
            update::install_update,
            update::cancel_update,
            update::restart_after_update,
            update::open_release_page,
        ])
        .run(tauri::generate_context!())
        .expect("falha ao iniciar o Raven");
}
