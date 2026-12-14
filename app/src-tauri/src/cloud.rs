//! Conta Google e sincronização dos ajustes com o Drive do próprio usuário
//! (pasta oculta `drive.appdata`). O motor está em `raven-sync`; aqui ficam as
//! seções do Raven, o laço de fundo e os comandos da tela.
//!
//! Seções:
//! - `appearance`: tema, densidade, zoom, layout e idioma (vêm da tela);
//! - `ai`: ajustes da IA (as chaves `*_key` são segredos);
//! - `workspaces`: lista de recentes (só entram os caminhos que existem aqui);
//! - `secrets`: valores das variáveis secretas dos ambientes, por workspace
//!   (só preenchem o que está faltando neste computador).
//!
//! Segredos só saem cifrados com a senha de sincronização (Argon2id + XChaCha20).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use raven_sync::crypto::{self, Sealed};
use raven_sync::payload::Secrets;
use raven_sync::{Client, Local, Service, StoredKey, SyncError, SyncKey, SyncState, engine};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;

pub const SECTIONS: [&str; 4] = ["appearance", "ai", "workspaces", "secrets"];

/// O que fica em `cloud.json` (só o dono lê).
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    email: Option<String>,
    name: Option<String>,
    /// Refresh token cifrado com a chave local (`sync.key`).
    refresh: Option<Sealed>,
    state: SyncState,
    secrets: bool,
    off: Vec<String>,
    key: Option<StoredKey>,
    appearance: Value,
    /// Segredos que chegaram do Drive e esperam a senha.
    locked: Option<Secrets>,
}

#[derive(Clone, Serialize)]
pub struct CloudState {
    available: bool,
    signed_in: bool,
    email: Option<String>,
    name: Option<String>,
    signing_in: bool,
    syncing: bool,
    last_sync: Option<u64>,
    error: Option<String>,
    needs_password: bool,
    has_password: bool,
    secrets: bool,
    off: Vec<String>,
}

#[derive(Default)]
struct Runtime {
    signing_in: bool,
    syncing: bool,
    error: Option<String>,
    last_try: Option<Instant>,
    dirty_since: Option<Instant>,
    failed: bool,
    force: bool,
}

pub struct Cloud {
    path: PathBuf,
    local: crypto::Key,
    service: Service,
    saved: Mutex<Saved>,
    rt: Mutex<Runtime>,
    cancel: AtomicBool,
    /// Conteúdo dos workspaces já lido, pela assinatura (tamanhos e datas) dos arquivos:
    /// o laço olha a cada 2 s e não precisa reler tudo.
    files: Mutex<std::collections::HashMap<PathBuf, (u64, Value)>>,
}

fn client() -> Client {
    // Build oficial: RAVEN_GOOGLE_CLIENT_ID/SECRET na compilação. Em desenvolvimento
    // dá para trocar na execução pelas mesmas variáveis.
    let id = std::env::var("RAVEN_GOOGLE_CLIENT_ID").ok();
    let secret = std::env::var("RAVEN_GOOGLE_CLIENT_SECRET").ok();
    Client::resolve(id.as_deref(), secret.as_deref())
}

pub fn open_browser(url: &str) {
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    if let Err(e) = r {
        eprintln!("raven: não foi possível abrir o navegador: {e}");
    }
}

impl Cloud {
    pub fn new(config_dir: &Path) -> Self {
        let path = config_dir.join("cloud.json");
        let saved: Saved = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let local = crypto::local_key(config_dir).unwrap_or_else(|e| {
            eprintln!("raven: chave local da sincronização: {e}");
            crypto::random()
        });
        Self {
            path,
            local,
            service: Service::google(client()),
            saved: Mutex::new(saved),
            rt: Mutex::new(Runtime::default()),
            cancel: AtomicBool::new(false),
            files: Mutex::new(Default::default()),
        }
    }

    fn save(&self, s: &Saved) {
        let text = serde_json::to_string_pretty(s).unwrap_or_default();
        if let Err(e) = crate::settings::write_private(&self.path, &text) {
            eprintln!("raven: não foi possível salvar cloud.json: {e}");
        }
    }

    fn refresh_token(&self, s: &Saved) -> Option<String> {
        s.refresh
            .as_ref()
            .and_then(|r| crypto::open_text(&self.local, r))
    }

    fn key(&self, s: &Saved) -> Option<SyncKey> {
        s.key.as_ref().and_then(|k| k.open(&self.local))
    }

    pub fn state(&self) -> CloudState {
        let s = self.saved.lock().unwrap();
        let rt = self.rt.lock().unwrap();
        CloudState {
            available: self.service.client.is_set(),
            signed_in: s.refresh.is_some(),
            email: s.email.clone(),
            name: s.name.clone(),
            signing_in: rt.signing_in,
            syncing: rt.syncing,
            last_sync: (s.state.last_sync > 0).then_some(s.state.last_sync),
            error: rt.error.clone(),
            needs_password: s.secrets && s.locked.is_some(),
            has_password: s.key.is_some(),
            secrets: s.secrets,
            off: s.off.clone(),
        }
    }

    fn emit(&self, app: &AppHandle) {
        let _ = app.emit("cloud", self.state());
    }

    fn set_error(&self, app: &AppHandle, e: Option<String>) {
        self.rt.lock().unwrap().error = e;
        self.emit(app);
    }

    /// Pede uma rodada já (sem esperar o debounce).
    pub fn poke(&self) {
        self.rt.lock().unwrap().force = true;
    }

    // ----- seções -----

    fn sections(&self, app: &AppHandle, s: &Saved) -> BTreeMap<String, Value> {
        let state = app.state::<AppState>();
        let settings = state.settings.lock().unwrap().clone();
        let mut out = BTreeMap::new();
        let on = |id: &str| !s.off.iter().any(|o| o == id);
        if on("appearance") && s.appearance.is_object() {
            out.insert("appearance".into(), s.appearance.clone());
        }
        if on("ai") {
            out.insert(
                "ai".into(),
                serde_json::to_value(&settings.ai).unwrap_or(Value::Null),
            );
        }
        if on("workspaces") {
            let list: Vec<Value> = settings
                .recent
                .iter()
                .map(|p| json!({ "path": p, "id": workspace_id(p) }))
                .collect();
            out.insert("workspaces".into(), json!({ "list": list }));
        }
        if on("secrets") && s.secrets {
            out.insert("secrets".into(), env_secrets(&known_workspaces(&settings)));
        }
        if on("files") {
            let mut cache = self.files.lock().unwrap();
            for w in raven_core::home::workspaces(&settings.home()) {
                let Some(folder) = w.path.file_name().map(|f| f.to_string_lossy().into_owned())
                else {
                    continue;
                };
                let files = ws_files(&w.path);
                let sig = files_signature(&files);
                let value = match cache.get(&w.path) {
                    Some((old, v)) if *old == sig => v.clone(),
                    _ => {
                        let v = ws_value(&w.name, &w.path, &files);
                        cache.insert(w.path.clone(), (sig, v.clone()));
                        v
                    }
                };
                out.insert(
                    format!("{}{folder}", raven_sync::payload::ADOPT_PREFIX),
                    value,
                );
            }
        }
        out
    }

    /// Aplica o que veio do Drive. Devolve as seções como ficaram aqui.
    fn apply(&self, app: &AppHandle, apply: &BTreeMap<String, Value>, s: &mut Saved) {
        let state = app.state::<AppState>();
        let mut ai_changed = false;
        let mut envs_changed = false;
        for (id, data) in apply {
            match id.as_str() {
                "appearance" => {
                    s.appearance = data.clone();
                    let _ = app.emit("cloud-appearance", data);
                }
                "ai" => {
                    if let Ok(ai) = serde_json::from_value(data.clone()) {
                        state.settings.lock().unwrap().ai = ai;
                        ai_changed = true;
                    }
                }
                "workspaces" => {
                    let mut set = state.settings.lock().unwrap();
                    let list = data["list"].as_array().cloned().unwrap_or_default();
                    for item in list {
                        let Some(p) = item["path"].as_str().map(PathBuf::from) else {
                            continue;
                        };
                        if !set.recent.contains(&p)
                            && p.join(raven_core::workspace::CONFIG_FILE).is_file()
                            && set.recent.len() < 8
                        {
                            set.recent.push(p);
                        }
                    }
                }
                "secrets" => {
                    let known = known_workspaces(&state.settings.lock().unwrap());
                    envs_changed |= fill_env_secrets(&known, data);
                }
                id if id.starts_with(raven_sync::payload::ADOPT_PREFIX) => {
                    let home = state.settings.lock().unwrap().home();
                    let folder = &id[raven_sync::payload::ADOPT_PREFIX.len()..];
                    let dir = home.join(raven_core::home::folder_name(folder));
                    match write_ws(&dir, data) {
                        Ok(true) => {
                            self.files.lock().unwrap().remove(&dir);
                            if state.session.info().is_some_and(|i| i.root == dir) {
                                envs_changed = true;
                            }
                            let _ = app.emit("workspaces-changed", ());
                        }
                        Ok(false) => {}
                        Err(e) => eprintln!("raven: sincronizar o workspace {folder}: {e}"),
                    }
                }
                _ => {}
            }
        }
        state.save_settings();
        if ai_changed {
            let _ = app.emit("cloud-ai", ());
        }
        if envs_changed {
            state.session.refresh_after_external_change();
        }
        let _ = app.emit("cloud-applied", ());
    }

    // ----- uma rodada -----

    fn round(&self, app: &AppHandle) {
        let (refresh, sections, sync_secrets, key, mut st) = {
            let s = self.saved.lock().unwrap();
            let Some(refresh) = self.refresh_token(&s) else {
                return;
            };
            (
                refresh,
                self.sections(app, &s),
                s.secrets,
                self.key(&s),
                s.state.clone(),
            )
        };
        {
            let mut rt = self.rt.lock().unwrap();
            rt.syncing = true;
            rt.last_try = Some(Instant::now());
            rt.force = false;
        }
        self.emit(app);
        let local = Local {
            sections: &sections,
            sync_secrets,
            key: key.as_ref(),
        };
        let r = st.sync(&self.service, &refresh, &local, engine::now_ms());
        let mut s = self.saved.lock().unwrap();
        let error = match r {
            Ok(out) => {
                if out.locked.is_some() {
                    s.locked = out.locked.clone();
                } else if out.secrets.is_some() {
                    s.locked = None;
                }
                s.state = st;
                if !out.apply.is_empty() {
                    self.apply(app, &out.apply, &mut s);
                    let now = self.sections(app, &s);
                    for id in out.apply.keys() {
                        if let Some(v) = now.get(id) {
                            s.state.rehash(id, v);
                        }
                    }
                }
                None
            }
            Err(SyncError::EntrarDeNovo(m)) => {
                s.refresh = None;
                Some(format!("entre de novo na conta Google: {m}"))
            }
            Err(e) => Some(e.to_string()),
        };
        self.save(&s);
        drop(s);
        {
            let mut rt = self.rt.lock().unwrap();
            rt.syncing = false;
            rt.failed = error.is_some();
            if error.is_none() {
                rt.dirty_since = None;
            }
            rt.error = error;
        }
        self.emit(app);
    }

    /// Laço de fundo: olha mudanças a cada 2 s e sincroniza quando convém.
    pub fn start(app: AppHandle) {
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(2));
                let cloud = app.state::<Cloud>();
                let go = {
                    let mut s = cloud.saved.lock().unwrap();
                    if s.refresh.is_none() || !cloud.service.client.is_set() {
                        continue;
                    }
                    let sections = cloud.sections(&app, &s);
                    let key = cloud.key(&s);
                    let local = Local {
                        sections: &sections,
                        sync_secrets: s.secrets,
                        key: key.as_ref(),
                    };
                    let changed = s.state.notice_changes(&local, engine::now_ms());
                    let mut rt = cloud.rt.lock().unwrap();
                    if changed && rt.dirty_since.is_none() {
                        rt.dirty_since = Some(Instant::now());
                    }
                    let since = rt.last_try.map(|t| t.elapsed());
                    let dirty = rt.dirty_since.map(|t| t.elapsed());
                    !rt.syncing && (rt.force || engine::due(since, dirty, rt.failed))
                };
                if go {
                    cloud.round(&app);
                }
            }
        });
    }
}

/// Recentes e os da pasta do Raven (para os segredos dos ambientes).
fn known_workspaces(settings: &crate::settings::Settings) -> Vec<PathBuf> {
    let mut out = settings.recent.clone();
    for w in raven_core::home::workspaces(&settings.home()) {
        if !out.contains(&w.path) {
            out.push(w.path);
        }
    }
    out
}

// ----- conteúdo dos workspaces da pasta do Raven -----
// Cada workspace vira uma seção `ws:<pasta>` com os arquivos de texto (raven.yaml,
// collections, ambientes). Os `.secret.yaml` ficam de fora: vão cifrados pela seção
// de segredos. Os arquivos vão numa lista de {p, c} para nenhum nome de arquivo ser
// confundido com um campo secreto.

const MAX_FILE: u64 = 1024 * 1024;

/// (caminho relativo com `/`, tamanho, modificação em ms) dos arquivos sincronizáveis.
fn ws_files(root: &Path) -> Vec<(String, u64, u128)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') && name != ".gitignore" {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                stack.push(p);
                continue;
            }
            if name.ends_with(".secret.yaml") || meta.len() > MAX_FILE {
                continue;
            }
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis());
            out.push((rel, meta.len(), mtime));
        }
    }
    out.sort();
    out
}

fn files_signature(files: &[(String, u64, u128)]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    files.hash(&mut h);
    h.finish()
}

fn ws_value(name: &str, root: &Path, files: &[(String, u64, u128)]) -> Value {
    let list: Vec<Value> = files
        .iter()
        .filter_map(|(rel, _, _)| {
            let c = std::fs::read_to_string(root.join(rel)).ok()?;
            Some(json!({ "p": rel, "c": c }))
        })
        .collect();
    json!({ "name": name, "files": list })
}

/// Deixa a pasta igual ao que veio (sem tocar nos .secret.yaml). `true` se mudou algo.
fn write_ws(dir: &Path, data: &Value) -> std::io::Result<bool> {
    let Some(list) = data["files"].as_array() else {
        return Ok(false);
    };
    let mut keep = std::collections::HashSet::new();
    let mut changed = false;
    for f in list {
        let (Some(rel), Some(c)) = (f["p"].as_str(), f["c"].as_str()) else {
            continue;
        };
        // Nada de sair da pasta do workspace.
        let rel_path = Path::new(rel);
        if rel_path.is_absolute()
            || rel_path
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            continue;
        }
        keep.insert(rel.to_string());
        let path = dir.join(rel_path);
        if std::fs::read_to_string(&path).ok().as_deref() == Some(c) {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, c)?;
        changed = true;
    }
    for (rel, _, _) in ws_files(dir) {
        if !keep.contains(&rel) {
            let _ = std::fs::remove_file(dir.join(&rel));
            changed = true;
        }
    }
    Ok(changed)
}

// ----- workspaces e segredos dos ambientes -----

/// Identidade de um workspace entre computadores: o remote do git, se houver;
/// senão o nome do workspace.
fn workspace_id(root: &Path) -> String {
    if let Ok(cfg) = std::fs::read_to_string(root.join(".git/config")) {
        let mut in_origin = false;
        for line in cfg.lines().map(str::trim) {
            if line.starts_with('[') {
                in_origin = line == "[remote \"origin\"]";
            } else if in_origin && let Some(url) = line.strip_prefix("url") {
                let url = url.trim_start().trim_start_matches('=').trim();
                return url.trim_end_matches(".git").to_string();
            }
        }
    }
    raven_core::workspace::Workspace::open(root)
        .map(|w| w.config.name.clone())
        .unwrap_or_else(|_| {
            root.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
}

/// `{ "<workspace>": { "<ambiente>": { "<variável>": { "secret": "<valor>" } } } }`
fn env_secrets(recent: &[PathBuf]) -> Value {
    let mut out = serde_json::Map::new();
    for root in recent {
        let Ok(ws) = raven_core::workspace::Workspace::open(root) else {
            continue;
        };
        let mut envs = serde_json::Map::new();
        for name in ws.list_environments().unwrap_or_default() {
            let Ok(env) = ws.read_environment(&name) else {
                continue;
            };
            let vars: serde_json::Map<String, Value> = env
                .variables
                .into_iter()
                .filter(|v| v.secret && !v.value.is_empty())
                .map(|v| (v.key, json!({ "secret": v.value })))
                .collect();
            if !vars.is_empty() {
                envs.insert(name, Value::Object(vars));
            }
        }
        if !envs.is_empty() {
            out.insert(workspace_id(root), Value::Object(envs));
        }
    }
    Value::Object(out)
}

/// Preenche só os segredos que faltam aqui (variável inexistente ou vazia).
fn fill_env_secrets(recent: &[PathBuf], data: &Value) -> bool {
    let mut changed = false;
    for root in recent {
        let Some(envs) = data.get(workspace_id(root)).and_then(Value::as_object) else {
            continue;
        };
        let Ok(ws) = raven_core::workspace::Workspace::open(root) else {
            continue;
        };
        for (name, vars) in envs {
            let Ok(mut env) = ws.read_environment(name) else {
                continue;
            };
            let mut touched = false;
            for (key, v) in vars.as_object().into_iter().flatten() {
                let Some(value) = v["secret"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                match env.variables.iter_mut().find(|x| &x.key == key) {
                    Some(x) if x.value.is_empty() => {
                        x.value = value.into();
                        x.secret = true;
                        touched = true;
                    }
                    Some(_) => {}
                    None => {
                        env.variables.push(raven_core::workspace::EnvVar {
                            key: key.clone(),
                            value: value.into(),
                            secret: true,
                        });
                        touched = true;
                    }
                }
            }
            if touched && ws.write_environment(&env).is_ok() {
                changed = true;
            }
        }
    }
    changed
}

// ----- comandos -----

type Res<T> = Result<T, String>;

#[tauri::command]
pub fn cloud_state(cloud: tauri::State<'_, Cloud>) -> CloudState {
    cloud.state()
}

#[tauri::command]
pub fn cloud_sign_in(app: AppHandle) -> Res<()> {
    let cloud = app.state::<Cloud>();
    if !cloud.service.client.is_set() {
        return Err(SyncError::SemCliente.to_string());
    }
    {
        let mut rt = cloud.rt.lock().unwrap();
        if rt.signing_in {
            return Ok(());
        }
        rt.signing_in = true;
        rt.error = None;
    }
    cloud.cancel.store(false, Ordering::SeqCst);
    cloud.emit(&app);
    std::thread::spawn(move || {
        let cloud = app.state::<Cloud>();
        let r = raven_sync::oauth::sign_in(
            &cloud.service.endpoints,
            &cloud.service.client,
            &open_browser,
            &cloud.cancel,
            raven_sync::oauth::TIMEOUT,
        );
        let error = match r {
            Ok(who) => {
                let mut s = cloud.saved.lock().unwrap();
                s.refresh = Some(crypto::seal_text(&cloud.local, &who.refresh_token));
                s.email = Some(who.email);
                s.name = Some(who.name).filter(|n| !n.is_empty());
                s.state.reset();
                s.locked = None;
                cloud.save(&s);
                None
            }
            Err(SyncError::Cancelado) => None,
            Err(e) => Some(e.to_string()),
        };
        {
            let mut rt = cloud.rt.lock().unwrap();
            rt.signing_in = false;
            rt.error = error;
            rt.force = true;
            rt.last_try = None;
        }
        cloud.emit(&app);
    });
    Ok(())
}

#[tauri::command]
pub fn cloud_cancel_sign_in(cloud: tauri::State<'_, Cloud>) {
    cloud.cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub async fn cloud_sign_out(app: AppHandle, erase: bool) -> Res<()> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let cloud = handle.state::<Cloud>();
        let refresh = cloud.refresh_token(&cloud.saved.lock().unwrap());
        if let Some(r) = &refresh {
            if erase {
                engine::delete_remote(&cloud.service, r).map_err(|e| e.to_string())?;
            }
            let _ = engine::sign_out(&cloud.service, r);
        }
        let mut s = cloud.saved.lock().unwrap();
        let keep = Saved {
            secrets: s.secrets,
            off: std::mem::take(&mut s.off),
            appearance: std::mem::take(&mut s.appearance),
            ..Default::default()
        };
        *s = keep;
        cloud.save(&s);
        drop(s);
        *cloud.rt.lock().unwrap() = Runtime::default();
        cloud.emit(&handle);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn cloud_sync_now(cloud: tauri::State<'_, Cloud>) {
    cloud.poke();
}

#[tauri::command]
pub async fn cloud_set_password(app: AppHandle, password: String) -> Res<()> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let cloud = handle.state::<Cloud>();
        let key = SyncKey::create(&password).map_err(|e| e.to_string())?;
        let mut s = cloud.saved.lock().unwrap();
        s.key = Some(key.store(&cloud.local));
        s.locked = None;
        let sections = cloud.sections(&handle, &s);
        s.state.password_set(&sections, engine::now_ms());
        cloud.save(&s);
        drop(s);
        cloud.poke();
        cloud.set_error(&handle, None);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cloud_unlock(app: AppHandle, password: String) -> Res<()> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let cloud = handle.state::<Cloud>();
        let mut s = cloud.saved.lock().unwrap();
        let Some(locked) = s.locked.clone() else {
            return Ok(());
        };
        let sections = cloud.sections(&handle, &s);
        let un = s
            .state
            .unlock(&locked, &password, &sections)
            .map_err(|e| e.to_string())?;
        s.key = Some(un.key.store(&cloud.local));
        s.locked = None;
        if !un.apply.is_empty() {
            cloud.apply(&handle, &un.apply, &mut s);
        }
        cloud.save(&s);
        drop(s);
        cloud.emit(&handle);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn cloud_options(app: AppHandle, secrets: bool, off: Vec<String>) -> CloudState {
    let cloud = app.state::<Cloud>();
    {
        let mut s = cloud.saved.lock().unwrap();
        s.secrets = secrets;
        s.off = off
            .into_iter()
            .filter(|o| SECTIONS.contains(&o.as_str()))
            .collect();
        cloud.save(&s);
    }
    cloud.poke();
    let st = cloud.state();
    let _ = app.emit("cloud", st.clone());
    st
}

#[tauri::command]
pub fn cloud_put_appearance(cloud: tauri::State<'_, Cloud>, data: Value) {
    let mut s = cloud.saved.lock().unwrap();
    if s.appearance != data {
        s.appearance = data;
        cloud.save(&s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use raven_core::workspace::{EnvVar, Environment, Workspace};

    fn ws(dir: &Path, name: &str, vars: &[(&str, &str, bool)]) -> PathBuf {
        let root = dir.join(name);
        std::fs::create_dir_all(&root).unwrap();
        let w = Workspace::init(&root, name).unwrap();
        w.write_environment(&Environment {
            name: "dev".into(),
            variables: vars
                .iter()
                .map(|(k, v, s)| EnvVar {
                    key: (*k).into(),
                    value: (*v).into(),
                    secret: *s,
                })
                .collect(),
        })
        .unwrap();
        root
    }

    #[test]
    fn segredos_dos_ambientes_vao_e_so_preenchem_o_que_falta() {
        let dir = tempfile::tempdir().unwrap();
        let a = ws(
            dir.path(),
            "loja",
            &[("url", "http://x", false), ("token", "abc", true)],
        );
        let data = env_secrets(std::slice::from_ref(&a));
        assert_eq!(
            data,
            json!({ "loja": { "dev": { "token": { "secret": "abc" } } } })
        );
        // Só valores secretos saem: o público fica de fora.
        assert!(!data.to_string().contains("http://x"));

        // Outro computador: mesmo workspace, segredo vazio e um já preenchido.
        let other = tempfile::tempdir().unwrap();
        let b = ws(other.path(), "loja", &[("token", "", true)]);
        assert!(fill_env_secrets(std::slice::from_ref(&b), &data));
        let env = Workspace::open(&b)
            .unwrap()
            .read_environment("dev")
            .unwrap();
        assert_eq!(env.variables[0].value, "abc");

        // Valor local diferente não é sobrescrito.
        let c = ws(
            dir.path().join("c").as_path(),
            "loja",
            &[("token", "meu", true)],
        );
        assert!(!fill_env_secrets(std::slice::from_ref(&c), &data));
        let env = Workspace::open(&c)
            .unwrap()
            .read_environment("dev")
            .unwrap();
        assert_eq!(env.variables[0].value, "meu");
    }

    #[test]
    fn workspace_pelo_remote_do_git() {
        let dir = tempfile::tempdir().unwrap();
        let a = ws(dir.path(), "api", &[]);
        assert_eq!(workspace_id(&a), "api");
        std::fs::create_dir_all(a.join(".git")).unwrap();
        std::fs::write(
            a.join(".git/config"),
            "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = git@github.com:x/api.git\n",
        )
        .unwrap();
        assert_eq!(workspace_id(&a), "git@github.com:x/api");
    }
}
