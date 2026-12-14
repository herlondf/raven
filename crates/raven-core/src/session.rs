//! Sessão: o workspace aberto, o ambiente ativo e tudo que se faz com eles.
//!
//! Tela, MCP e monitors passam por aqui. Cada ação emite um [`Event`]; o app
//! repassa os eventos para a tela, então o que o MCP faz aparece na hora.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::http::Response;
use crate::script::{self, Phase, ScriptInput, ScriptRequest, TestResult};
use crate::workspace::{EnvVar, Environment, FolderConfig, Node, Workspace};
use crate::{Body, Error, Part, Request, resolve_vars};

pub type Listener = Arc<dyn Fn(&Event) + Send + Sync>;

// Eventos vivem pouco (vão direto para a tela); não vale a pena encaixotar.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    WorkspaceOpened {
        info: WorkspaceInfo,
    },
    WorkspaceClosed,
    TreeChanged,
    /// OAuth 2 (authorization code): abriu o login no navegador.
    OauthLogin {
        url: String,
    },
    /// Commit feito (pela tela ou pela IA): a tela relê o status do git.
    GitChanged,
    /// Cookies apagados pela tela ou pela IA (os que chegam vêm junto com RequestSent).
    CookiesChanged,
    /// Mensagem nova numa conexão WebSocket/SSE.
    StreamMessage {
        id: String,
        message: crate::stream::Message,
    },
    /// Conexão abriu ou fechou.
    StreamState {
        info: crate::stream::Info,
    },
    EnvironmentsChanged {
        name: Option<String>,
    },
    ActiveEnvironment {
        name: Option<String>,
    },
    /// Pede à tela para abrir a requisição numa aba (usado pelo MCP).
    OpenRequest {
        path: String,
    },
    RequestSent {
        outcome: SendOutcome,
    },
    RunStarted {
        target: String,
        total: usize,
    },
    RunProgress {
        item: RunItem,
        done: usize,
        total: usize,
    },
    RunFinished {
        report: RunReport,
    },
    Mock {
        status: crate::mock::MockStatus,
    },
    MockHit {
        hit: crate::mock::MockHit,
    },
    Webhook {
        status: crate::webhook::WebhookStatus,
    },
    WebhookReceived {
        event: crate::webhook::WebhookEvent,
    },
    MonitorResult {
        result: crate::monitor::MonitorResult,
    },
    RecordingMode {
        enabled: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub root: PathBuf,
    pub name: String,
    pub environments: Vec<String>,
    pub active_environment: Option<String>,
}

/// A requisição como saiu, com variáveis já trocadas.
#[derive(Debug, Clone, Serialize)]
pub struct SentRequest {
    pub method: String,
    pub url: String,
    pub headers: IndexMap<String, String>,
    pub body: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SendOutcome {
    pub path: Option<String>,
    pub name: String,
    pub environment: Option<String>,
    pub sent: Option<SentRequest>,
    pub response: Option<Response>,
    /// Erro de rede, de montagem ou de script.
    pub error: Option<String>,
    pub tests: Vec<TestResult>,
    pub logs: Vec<String>,
}

impl SendOutcome {
    pub fn passed(&self) -> bool {
        self.error.is_none() && self.tests.iter().all(|t| t.passed)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RunItem {
    /// Volta do runner (0 = primeira). Com dados, uma volta por linha.
    #[serde(default)]
    pub iteration: usize,
    pub path: String,
    pub name: String,
    pub method: String,
    pub status: Option<u16>,
    pub elapsed_ms: Option<u64>,
    pub error: Option<String>,
    pub tests: Vec<TestResult>,
    pub passed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunReport {
    pub target: String,
    pub environment: Option<String>,
    pub iterations: usize,
    pub items: Vec<RunItem>,
    pub requests: usize,
    pub failed_requests: usize,
    pub tests: usize,
    pub failed_tests: usize,
    pub duration_ms: u64,
    pub passed: bool,
}

/// Como rodar uma pasta: ambiente, dados por iteração, atraso.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RunOptions {
    #[serde(default)]
    pub environment: Option<String>,
    /// Uma linha por volta; as chaves viram variáveis (acima do ambiente).
    #[serde(default)]
    pub data: Vec<HashMap<String, String>>,
    /// Voltas sem dados (padrão 1). Com dados, vale o número de linhas.
    #[serde(default)]
    pub iterations: Option<usize>,
    /// Espera entre uma requisição e a próxima.
    #[serde(default)]
    pub delay_ms: u64,
    /// Para na primeira requisição que falhar.
    #[serde(default)]
    pub bail: bool,
}

#[derive(Default)]
struct State {
    workspace: Option<Workspace>,
    active_env: Option<String>,
    /// `vars.set` dos scripts. Vale até fechar o workspace.
    runtime_vars: HashMap<String, String>,
    recording: bool,
}

pub struct Session {
    /// Um cliente por combinação de ajustes de rede (redirecionamento, TLS, proxy...).
    clients: Mutex<HashMap<String, reqwest::Client>>,
    last_run: Mutex<Option<RunReport>>,
    cookies: Arc<crate::cookies::CookieJar>,
    state: RwLock<State>,
    listeners: Arc<RwLock<Vec<Listener>>>,
    streams: crate::stream::Streams,
    pub(crate) servers: Mutex<crate::servers::Servers>,
    pub(crate) history: Mutex<Option<crate::history::History>>,
    oauth: crate::auth::TokenCache,
}

/// Uma variável como a requisição a enxerga (ver `Session::variables`).
#[derive(Debug, Clone, Serialize)]
pub struct VarInfo {
    pub key: String,
    pub value: String,
    /// "workspace", "pasta X", "ambiente dev" ou "script (vars.set)".
    pub source: String,
    pub secret: bool,
}

impl Session {
    /// Código que faz a requisição (ver `codegen::LANGS`), com o ambiente ativo:
    /// headers da pasta, variáveis trocadas e auth aplicada. Scripts não rodam;
    /// no OAuth 2 o token entra como marcador, sem pedir ao servidor.
    pub async fn generate_code(
        &self,
        path: Option<&str>,
        req: Request,
        lang: &str,
    ) -> Result<String, Error> {
        let req = self.resolved(path, req, false).await?;
        crate::codegen::generate(&req, lang)
    }

    /// A requisição pronta para sair: `:params`, headers da pasta, variáveis
    /// e auth. Scripts não rodam. Sem `real_oauth`, o OAuth 2 vira um marcador.
    async fn resolved(
        &self,
        path: Option<&str>,
        mut req: Request,
        real_oauth: bool,
    ) -> Result<Request, Error> {
        req.url = crate::model::apply_path_params(&req.url, &req.path_params);
        req.graphql_as_json();
        let ws = self.workspace().ok();
        let inherited = match (&ws, path) {
            (Some(ws), Some(p)) => ws.inherited(p)?,
            (Some(ws), None) => crate::workspace::Inherited {
                variables: ws.config.variables.clone().into_iter().collect(),
                ..Default::default()
            },
            _ => Default::default(),
        };
        for (k, v) in inherited.headers.iter().rev() {
            if !req.headers.keys().any(|h| h.eq_ignore_ascii_case(k)) {
                req.headers.shift_insert(0, k.clone(), v.clone());
            }
        }
        let mut vars = inherited.variables.clone();
        if let (Some(ws), Some(env)) = (&ws, self.active_environment()) {
            vars.extend(ws.environment_vars(&env)?);
        }
        vars.extend(self.runtime_vars());
        if let Ok(text) = serde_json::to_string(&req) {
            crate::vars::add_dynamic(&mut vars, &text);
        }
        let auth = match &req.auth {
            Some(a) if *a != crate::Auth::Inherit => Some(a.clone()),
            _ => inherited.auth.as_ref().map(|(a, _)| a.clone()),
        };
        match auth {
            Some(crate::Auth::Oauth2 { .. }) if !real_oauth => {
                if !req
                    .headers
                    .keys()
                    .any(|h| h.eq_ignore_ascii_case("authorization"))
                {
                    req.headers
                        .insert("Authorization".into(), "Bearer <token OAuth 2>".into());
                }
            }
            Some(a) => {
                let client = self.client_for(&req.options, &resolve_vars(&req.url, &vars))?;
                crate::auth::apply(&client, &self.oauth, &a, &mut req, &vars).await?
            }
            None => {}
        }
        // Assinadas no envio (SigV4, Digest, OAuth 1): ficam, para o código gerado.
        req.auth = req
            .auth
            .take()
            .filter(crate::Auth::signs_request)
            .map(|a| crate::auth::with_vars(&a, &vars));
        let r = |s: &str| resolve_vars(s, &vars);
        req.url = r(req.url.trim());
        req.headers = req.headers.iter().map(|(k, v)| (r(k), r(v))).collect();
        if let Some(b) = &mut req.body {
            for t in [&mut b.json, &mut b.text, &mut b.binary]
                .into_iter()
                .flatten()
            {
                *t = r(t);
            }
            if let Some(f) = &mut b.form {
                *f = f.iter().map(|(k, v)| (r(k), r(v))).collect();
            }
            if let Some(m) = &mut b.multipart {
                *m = m
                    .iter()
                    .map(|(k, p)| {
                        let p = match p {
                            Part::Text(v) => Part::Text(r(v)),
                            Part::File { file } => Part::File { file: r(file) },
                        };
                        (r(k), p)
                    })
                    .collect();
            }
        }
        Ok(req)
    }

    // ---------- WebSocket e SSE ----------

    fn stream_emitter(&self) -> crate::stream::Emit {
        let listeners = self.listeners.clone();
        Arc::new(move |e| {
            let event = match e {
                crate::stream::StreamEvent::Message { id, message } => {
                    Event::StreamMessage { id, message }
                }
                crate::stream::StreamEvent::State { info } => Event::StreamState { info },
            };
            for l in listeners.read().unwrap().iter() {
                l(&event);
            }
        })
    }

    /// Abre uma conexão WebSocket (método WS ou URL ws://) ou SSE (método SSE).
    /// O id é o caminho da requisição (ou "avulsa:N"); abrir de novo reconecta.
    pub async fn stream_open(
        &self,
        path: Option<&str>,
        req: Request,
    ) -> Result<crate::stream::Info, Error> {
        let kind = crate::stream::Kind::of(&req.method, &req.url).ok_or_else(|| {
            Error::Other("para conexão aberta use o método WS (ou URL ws://) ou SSE".into())
        })?;
        let id = path
            .map(String::from)
            .unwrap_or_else(|| self.streams.scratch_id());
        let req = self.resolved(path, req, true).await?;
        let client = self.client_for(&req.options, &req.url)?;
        Ok(self
            .streams
            .open(id, kind, &req, client, self.stream_emitter()))
    }

    /// Manda pelo WebSocket, trocando as `{{variáveis}}` (pasta, ambiente,
    /// execução e dinâmicas). Devolve o texto que foi.
    pub fn stream_send(&self, id: &str, text: &str) -> Result<String, Error> {
        let ws = self.workspace().ok();
        let mut vars: HashMap<String, String> = match &ws {
            Some(w) => w
                .inherited(id)
                .map(|i| i.variables)
                .unwrap_or_else(|_| w.config.variables.clone().into_iter().collect()),
            None => HashMap::new(),
        };
        if let (Some(w), Some(env)) = (&ws, self.active_environment()) {
            vars.extend(w.environment_vars(&env)?);
        }
        vars.extend(self.runtime_vars());
        crate::vars::add_dynamic(&mut vars, text);
        let text = resolve_vars(text, &vars);
        self.streams.send(id, &text)?;
        Ok(text)
    }

    pub fn stream_close(&self, id: &str) -> bool {
        self.streams.close(id, &self.stream_emitter())
    }

    pub fn streams(&self) -> Vec<crate::stream::Info> {
        self.streams.list()
    }

    pub fn stream_info(&self, id: &str) -> Option<crate::stream::Info> {
        self.streams.info(id)
    }

    /// Mensagens da conexão depois de `after` (0 = todas).
    pub fn stream_messages(
        &self,
        id: &str,
        after: u64,
    ) -> Result<Vec<crate::stream::Message>, Error> {
        self.streams.messages(id, after)
    }

    /// A autenticação que a requisição herdaria das pastas, e de qual pasta vem.
    pub fn inherited_auth(
        &self,
        request_path: &str,
    ) -> Result<Option<(crate::Auth, String)>, Error> {
        Ok(self.workspace()?.inherited(request_path)?.auth)
    }

    /// Troca quem abre o login do OAuth 2 (testes simulam o navegador).
    pub fn set_url_opener(&self, f: crate::auth::Opener) {
        self.oauth.set_opener(f);
    }

    /// Esquece os tokens OAuth 2 guardados (o próximo envio pede outro).
    pub fn clear_oauth_tokens(&self) {
        self.oauth.clear();
    }

    pub fn new() -> Arc<Self> {
        // wss:// (tungstenite) e https (reqwest) usam o mesmo rustls.
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let s = Arc::new(Self {
            clients: Mutex::default(),
            last_run: Mutex::default(),
            cookies: Arc::default(),
            state: RwLock::default(),
            listeners: Arc::default(),
            streams: Default::default(),
            servers: Mutex::default(),
            history: Mutex::default(),
            oauth: crate::auth::TokenCache::default(),
        });
        // Login do OAuth 2: avisa a tela (mostra o link) e abre o navegador.
        let listeners = s.listeners.clone();
        s.oauth.set_opener(Arc::new(move |url: &str| {
            let event = Event::OauthLogin {
                url: url.to_string(),
            };
            for l in listeners.read().unwrap().iter() {
                l(&event);
            }
            crate::auth::open_in_browser(url);
        }));
        s
    }

    pub fn subscribe(&self, listener: Listener) {
        self.listeners.write().unwrap().push(listener);
    }

    /// Arquivos do workspace mudaram por fora (desfazer do assistente): a tela relê
    /// a árvore, os ambientes e o git.
    pub fn refresh_after_external_change(&self) {
        self.emit(Event::TreeChanged);
        self.emit(Event::EnvironmentsChanged { name: None });
        self.emit(Event::GitChanged);
    }

    pub(crate) fn emit(&self, event: Event) {
        for l in self.listeners.read().unwrap().iter() {
            l(&event);
        }
    }

    /// Cliente HTTP para os ajustes da requisição e da rede do workspace.
    /// Cliente HTTP para estes ajustes (e o certificado de cliente do host da URL).
    fn client_for(
        &self,
        opts: &crate::RequestOptions,
        url: &str,
    ) -> Result<reqwest::Client, Error> {
        self.build_client(opts, url, true)
    }

    /// `cache = false`: cliente novo, fora do cache (o de `pm.sendRequest`
    /// roda em outro runtime do tokio e não pode dividir conexões).
    fn build_client(
        &self,
        opts: &crate::RequestOptions,
        url: &str,
        cache: bool,
    ) -> Result<reqwest::Client, Error> {
        let ws = self.workspace().ok();
        let net = ws
            .as_ref()
            .map(|w| w.config.network.clone())
            .unwrap_or_default();
        let follow = opts.follow_redirects.unwrap_or(true);
        let verify = opts.verify_tls.unwrap_or(net.verify_tls);
        let timeout = opts.timeout_ms.unwrap_or(net.timeout_ms).max(1);
        let ca = match (&ws, net.ca_cert.trim()) {
            (_, "") => None,
            (Some(w), p) => Some(w.root.join(p)),
            (None, p) => Some(PathBuf::from(p)),
        };
        let rel = |p: &str| match &ws {
            Some(w) => w.root.join(p),
            None => PathBuf::from(p),
        };
        let identity = url::Url::parse(url).ok().and_then(|u| {
            let host = u.host_str()?.to_string();
            net.certificates
                .iter()
                .find(|c| c.matches(&host, u.port_or_known_default()))
                .cloned()
        });
        let key = format!(
            "{follow}|{verify}|{timeout}|{}|{:?}|{}|{:?}",
            net.proxy, ca, net.cookies, identity
        );
        if cache && let Some(c) = self.clients.lock().unwrap().get(&key) {
            return Ok(c.clone());
        }
        let mut b = reqwest::Client::builder()
            .gzip(true)
            .brotli(true)
            .deflate(true)
            .timeout(std::time::Duration::from_millis(timeout))
            .redirect(if follow {
                reqwest::redirect::Policy::limited(10)
            } else {
                reqwest::redirect::Policy::none()
            })
            .danger_accept_invalid_certs(!verify);
        if !net.proxy.trim().is_empty() {
            let p = reqwest::Proxy::all(net.proxy.trim())
                .map_err(|e| Error::Other(format!("proxy inválido ({}): {e}", net.proxy)))?;
            b = b.proxy(p);
        }
        if let Some(path) = ca {
            let pem = std::fs::read(&path).map_err(|e| Error::Io {
                path: path.clone(),
                source: e,
            })?;
            let cert = reqwest::Certificate::from_pem(&pem).map_err(|e| {
                Error::Other(format!("certificado inválido em {}: {e}", path.display()))
            })?;
            b = b.add_root_certificate(cert);
        }
        if let Some(c) = &identity {
            let read = |p: &str| {
                let path = rel(p.trim());
                std::fs::read(&path).map_err(|e| Error::Io { path, source: e })
            };
            let mut pem = read(&c.cert)?;
            if !c.key.trim().is_empty() {
                pem.push(b'\n');
                pem.extend(read(&c.key)?);
            }
            let id = reqwest::Identity::from_pem(&pem).map_err(|e| {
                Error::Other(format!(
                    "certificado de cliente de {} inválido (PEM com certificado e chave): {e}",
                    c.host
                ))
            })?;
            b = b.identity(id);
        }
        if net.cookies {
            b = b.cookie_provider(self.cookies.clone());
        }
        let c = b
            .build()
            .map_err(|e| Error::Other(format!("cliente HTTP: {e}")))?;
        if cache {
            self.clients.lock().unwrap().insert(key, c.clone());
        }
        Ok(c)
    }

    /// Cookies guardados no workspace aberto.
    pub fn cookies(&self) -> Vec<crate::cookies::Cookie> {
        self.cookies.list()
    }

    /// Apaga cookies: de um domínio (e nome), ou todos. Devolve quantos.
    pub fn delete_cookies(&self, domain: Option<&str>, name: Option<&str>) -> usize {
        let n = self.cookies.remove(domain, name);
        self.emit(Event::CookiesChanged);
        n
    }

    /// Cópia do workspace aberto.
    pub fn workspace(&self) -> Result<Workspace, Error> {
        self.state
            .read()
            .unwrap()
            .workspace
            .clone()
            .ok_or(Error::NoWorkspace)
    }

    pub fn info(&self) -> Option<WorkspaceInfo> {
        let st = self.state.read().unwrap();
        let ws = st.workspace.as_ref()?;
        Some(WorkspaceInfo {
            root: ws.root.clone(),
            name: ws.config.name.clone(),
            environments: ws.list_environments().unwrap_or_default(),
            active_environment: st.active_env.clone(),
        })
    }

    // ---------- workspace ----------

    pub fn open_workspace(self: &Arc<Self>, root: &Path) -> Result<WorkspaceInfo, Error> {
        let ws = Workspace::open(root)?;
        self.set_workspace(ws)
    }

    pub fn create_workspace(
        self: &Arc<Self>,
        root: &Path,
        name: &str,
    ) -> Result<WorkspaceInfo, Error> {
        let ws = Workspace::init(root, name)?;
        self.set_workspace(ws)
    }

    fn set_workspace(self: &Arc<Self>, ws: Workspace) -> Result<WorkspaceInfo, Error> {
        let envs = ws.list_environments()?;
        self.stop_servers();
        {
            let mut st = self.state.write().unwrap();
            // Mantém o ambiente se ele existir no novo workspace; senão, o primeiro.
            let active = st
                .active_env
                .take()
                .filter(|e| envs.contains(e))
                .or_else(|| envs.first().cloned());
            *st = State {
                workspace: Some(ws),
                active_env: active,
                runtime_vars: HashMap::new(),
                recording: st.recording,
            };
        }
        self.cookies.clear();
        self.clients.lock().unwrap().clear();
        self.streams.close_all(&self.stream_emitter());
        self.restart_monitors();
        let info = self.info().expect("acabou de abrir");
        self.emit(Event::WorkspaceOpened { info: info.clone() });
        Ok(info)
    }

    pub fn close_workspace(&self) {
        self.stop_servers();
        self.streams.close_all(&self.stream_emitter());
        let mut st = self.state.write().unwrap();
        st.workspace = None;
        st.active_env = None;
        st.runtime_vars.clear();
        drop(st);
        self.emit(Event::WorkspaceClosed);
    }

    pub fn tree(&self) -> Result<Vec<Node>, Error> {
        self.workspace()?.tree()
    }

    pub fn read_request(&self, path: &str) -> Result<Request, Error> {
        self.workspace()?.read_request(path)
    }

    pub fn save_request(&self, path: &str, req: &Request) -> Result<(), Error> {
        self.workspace()?.write_request(path, req)?;
        self.emit(Event::TreeChanged);
        Ok(())
    }

    pub fn create_request(&self, folder: &str, req: &Request) -> Result<String, Error> {
        let path = self.workspace()?.create_request(folder, req)?;
        self.emit(Event::TreeChanged);
        Ok(path)
    }

    pub fn create_folder(&self, parent: &str, name: &str) -> Result<String, Error> {
        let path = self.workspace()?.create_folder(parent, name)?;
        self.emit(Event::TreeChanged);
        Ok(path)
    }

    pub fn rename(&self, path: &str, new_name: &str) -> Result<String, Error> {
        let new_path = self.workspace()?.rename(path, new_name)?;
        self.emit(Event::TreeChanged);
        Ok(new_path)
    }

    /// Vai para a lixeira. Devolve o id para `restore`.
    pub fn delete(&self, path: &str) -> Result<String, Error> {
        let id = self.workspace()?.delete(path)?;
        self.emit(Event::TreeChanged);
        Ok(id)
    }

    pub fn restore(&self, trash_id: &str) -> Result<String, Error> {
        let path = self.workspace()?.restore(trash_id)?;
        self.emit(Event::TreeChanged);
        Ok(path)
    }

    pub fn move_item(&self, path: &str, dest_folder: &str) -> Result<String, Error> {
        let new_path = self.workspace()?.move_item(path, dest_folder)?;
        self.emit(Event::TreeChanged);
        Ok(new_path)
    }

    pub fn duplicate(&self, path: &str) -> Result<String, Error> {
        let new_path = self.workspace()?.duplicate(path)?;
        self.emit(Event::TreeChanged);
        Ok(new_path)
    }

    pub fn folder_config(&self, path: &str) -> Result<FolderConfig, Error> {
        self.workspace()?.folder_config(path)
    }

    pub fn save_folder_config(&self, path: &str, cfg: &FolderConfig) -> Result<(), Error> {
        self.workspace()?.write_folder_config(path, cfg)?;
        self.emit(Event::TreeChanged);
        Ok(())
    }

    /// Pede à tela para mostrar a requisição. Devolve o conteúdo.
    pub fn open_request(&self, path: &str) -> Result<Request, Error> {
        let req = self.read_request(path)?;
        self.emit(Event::OpenRequest { path: path.into() });
        Ok(req)
    }

    /// Altera a configuração do workspace (`raven.yaml`).
    pub fn update_config(
        &self,
        f: impl FnOnce(&mut crate::WorkspaceConfig),
    ) -> Result<crate::WorkspaceConfig, Error> {
        let mut st = self.state.write().unwrap();
        let ws = st.workspace.as_mut().ok_or(Error::NoWorkspace)?;
        f(&mut ws.config);
        ws.save_config()?;
        Ok(ws.config.clone())
    }

    /// Troca a configuração de rede do workspace.
    pub fn set_network(&self, net: crate::workspace::NetworkConfig) -> Result<(), Error> {
        self.update_config(|c| c.network = net)?;
        // Ajuste novo, cliente novo (a chave do cache já muda, mas libera os antigos).
        self.clients.lock().unwrap().clear();
        Ok(())
    }

    /// Importa um JSON exportado do Postman (collection ou ambiente).
    pub fn import_postman(
        &self,
        file: &Path,
        into: &str,
    ) -> Result<crate::postman::ImportReport, Error> {
        let text = std::fs::read_to_string(file).map_err(|e| Error::io(file, e))?;
        let ws = self.workspace()?;
        let rep = crate::postman::import(&ws, &text, into)?;
        if rep.kind == "environment" {
            self.emit(Event::EnvironmentsChanged {
                name: Some(rep.target.clone()),
            });
        } else {
            self.emit(Event::TreeChanged);
        }
        Ok(rep)
    }

    /// Importa de qualquer formato conhecido (Postman, OpenAPI/Swagger,
    /// Insomnia, HAR, ou a pasta de uma collection do Bruno).
    pub fn import_file(
        &self,
        file: &Path,
        into: &str,
    ) -> Result<crate::postman::ImportReport, Error> {
        let ws = self.workspace()?;
        let rep = crate::import::import_path(&ws, file, into)?;
        if rep.kind == "environment" {
            self.emit(Event::EnvironmentsChanged {
                name: Some(rep.target.clone()),
            });
        } else {
            self.emit(Event::TreeChanged);
            self.emit(Event::EnvironmentsChanged { name: None });
        }
        Ok(rep)
    }

    /// OpenAPI 3 (YAML) de uma pasta (ou tudo). Devolve o texto e os avisos.
    pub fn export_openapi(&self, target: &str) -> Result<(String, Vec<String>), Error> {
        let ws = self.workspace()?;
        let mut reqs = Vec::new();
        for p in ws.requests_in(target)? {
            let mut r = ws.read_request(&p)?;
            if crate::stream::Kind::of(&r.method, &r.url).is_some() {
                continue;
            }
            // Auth herdada da pasta também descreve a operação.
            if r.auth.is_none()
                && let Some((a, _)) = ws.inherited(&p)?.auth
            {
                r.auth = Some(a);
            }
            let rel = p.strip_prefix(target).unwrap_or(&p).trim_start_matches('/');
            reqs.push((rel.to_string(), r));
        }
        // Servidor: base_url como ficaria no ambiente ativo.
        let mut vars: HashMap<String, String> = match ws.inherited(target) {
            Ok(i) => i.variables,
            Err(_) => ws.config.variables.clone().into_iter().collect(),
        };
        if let Some(env) = self.active_environment() {
            vars.extend(ws.environment_vars(&env)?);
        }
        let server = vars
            .get("base_url")
            .map(|b| resolve_vars(b, &vars))
            .unwrap_or_default();
        let title = if target.is_empty() {
            ws.config.name.clone()
        } else {
            ws.folder_config(target)
                .ok()
                .and_then(|c| c.name)
                .unwrap_or_else(|| target.rsplit('/').next().unwrap_or(target).to_string())
        };
        Ok(crate::openapi::export(&title, &server, &reqs))
    }

    /// Guarda uma resposta como exemplo da requisição (o mock usa).
    pub fn save_example(&self, path: &str, example: crate::Example) -> Result<Request, Error> {
        let ws = self.workspace()?;
        let mut req = ws.read_request(path)?;
        match req.examples.iter_mut().find(|e| e.name == example.name) {
            Some(e) => *e = example,
            None => req.examples.push(example),
        }
        ws.write_request(path, &req)?;
        self.emit(Event::TreeChanged);
        Ok(req)
    }

    // ---------- ambientes ----------

    pub fn environments(&self) -> Result<Vec<String>, Error> {
        self.workspace()?.list_environments()
    }

    pub fn read_environment(&self, name: &str) -> Result<Environment, Error> {
        self.workspace()?.read_environment(name)
    }

    pub fn save_environment(&self, env: &Environment) -> Result<(), Error> {
        self.workspace()?.write_environment(env)?;
        self.emit(Event::EnvironmentsChanged {
            name: Some(env.name.clone()),
        });
        Ok(())
    }

    pub fn delete_environment(&self, name: &str) -> Result<(), Error> {
        self.workspace()?.delete_environment(name)?;
        let was_active = {
            let mut st = self.state.write().unwrap();
            let was = st.active_env.as_deref() == Some(name);
            if was {
                st.active_env = None;
            }
            was
        };
        self.emit(Event::EnvironmentsChanged { name: None });
        if was_active {
            self.emit(Event::ActiveEnvironment { name: None });
        }
        Ok(())
    }

    pub fn active_environment(&self) -> Option<String> {
        self.state.read().unwrap().active_env.clone()
    }

    pub fn set_active_environment(&self, name: Option<&str>) -> Result<(), Error> {
        let ws = self.workspace()?;
        if let Some(n) = name
            && !ws.list_environments()?.iter().any(|e| e == n)
        {
            return Err(Error::NotFound(format!("ambiente {n}")));
        }
        self.state.write().unwrap().active_env = name.map(Into::into);
        self.emit(Event::ActiveEnvironment {
            name: name.map(Into::into),
        });
        Ok(())
    }

    /// Todas as variáveis que valem para a requisição (`path`), com o valor
    /// efetivo e a camada de onde ele vem: workspace < pasta < ambiente < script.
    pub fn variables(&self, path: Option<&str>) -> Result<Vec<VarInfo>, Error> {
        let ws = self.workspace()?;
        let mut out: IndexMap<String, VarInfo> = IndexMap::new();
        let mut put = |key: String, value: String, source: String, secret: bool| {
            out.shift_remove(&key);
            out.insert(
                key.clone(),
                VarInfo {
                    key,
                    value,
                    source,
                    secret,
                },
            );
        };
        for (source, vars) in ws.variable_layers(path)? {
            for (k, v) in vars {
                put(k, v, source.clone(), false);
            }
        }
        if let Some(env) = self.active_environment() {
            for v in ws.read_environment(&env)?.variables {
                put(v.key, v.value, format!("ambiente {env}"), v.secret);
            }
        }
        for (k, v) in self.runtime_vars() {
            put(k, v, "script (vars.set)".into(), false);
        }
        let mut list: Vec<VarInfo> = out.into_values().collect();
        list.sort_by_key(|a| a.key.to_lowercase());
        Ok(list)
    }

    pub fn runtime_vars(&self) -> HashMap<String, String> {
        self.state.read().unwrap().runtime_vars.clone()
    }

    pub fn recording(&self) -> bool {
        self.state.read().unwrap().recording
    }

    pub fn set_recording(&self, enabled: bool) {
        self.state.write().unwrap().recording = enabled;
        self.emit(Event::RecordingMode { enabled });
    }

    // ---------- disparo ----------

    /// Dispara uma requisição com o ambiente ativo. `path` liga a requisição
    /// às pastas (variáveis, headers e scripts herdados); `None` = avulsa.
    pub async fn send(&self, path: Option<&str>, req: Request) -> SendOutcome {
        let env = self.active_environment();
        let outcome = self.execute(path, req, env, &HashMap::new()).await;
        self.record_history(&outcome);
        self.emit(Event::RequestSent {
            outcome: outcome.clone(),
        });
        outcome
    }

    /// Lê do disco e dispara.
    pub async fn send_path(&self, path: &str) -> Result<SendOutcome, Error> {
        let req = self.read_request(path)?;
        Ok(self.send(Some(path), req).await)
    }

    async fn execute(
        &self,
        path: Option<&str>,
        req: Request,
        env_name: Option<String>,
        data: &HashMap<String, String>,
    ) -> SendOutcome {
        let mut out = SendOutcome {
            path: path.map(Into::into),
            name: req.name.clone(),
            environment: env_name.clone(),
            sent: None,
            response: None,
            error: None,
            tests: Vec::new(),
            logs: Vec::new(),
        };
        if let Err(e) = self
            .execute_inner(path, req, env_name, data, &mut out)
            .await
        {
            out.error = Some(e.to_string());
        }
        out
    }

    async fn execute_inner(
        &self,
        path: Option<&str>,
        mut req: Request,
        env_name: Option<String>,
        data: &HashMap<String, String>,
        out: &mut SendOutcome,
    ) -> Result<(), Error> {
        if crate::stream::Kind::of(&req.method, &req.url).is_some() {
            return Err(Error::Other(
                "WebSocket e SSE ficam abertos: use Conectar (stream_open no MCP)".into(),
            ));
        }
        req.url = crate::model::apply_path_params(&req.url, &req.path_params);
        req.graphql_as_json();
        let ws = self.workspace().ok();
        let inherited = match (&ws, path) {
            (Some(ws), Some(p)) => ws.inherited(p)?,
            (Some(ws), None) => crate::workspace::Inherited {
                variables: ws.config.variables.clone().into_iter().collect(),
                ..Default::default()
            },
            _ => Default::default(),
        };
        let mut env: HashMap<String, String> = match (&ws, &env_name) {
            (Some(ws), Some(n)) => ws.environment_vars(n)?,
            _ => HashMap::new(),
        };
        let mut env_changes: IndexMap<String, Option<String>> = IndexMap::new();
        let mut runtime = self.runtime_vars();
        let mut var_changes: IndexMap<String, Option<String>> = IndexMap::new();

        // Headers da pasta entram quando a requisição não define o mesmo.
        for (k, v) in inherited.headers.iter().rev() {
            if !req.headers.keys().any(|h| h.eq_ignore_ascii_case(k)) {
                req.headers.shift_insert(0, k.clone(), v.clone());
            }
        }

        let mut pre: Vec<&str> = inherited
            .scripts
            .iter()
            .filter_map(|s| s.pre.as_deref())
            .collect();
        let mut post: Vec<&str> = inherited
            .scripts
            .iter()
            .filter_map(|s| s.post.as_deref())
            .collect();
        if let Some(s) = &req.scripts {
            pre.extend(s.pre.as_deref());
            post.extend(s.post.as_deref());
        }
        let pre: Vec<String> = pre
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .map(Into::into)
            .collect();
        let post: Vec<String> = post
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .map(Into::into)
            .collect();

        // Scripts veem `vars` = pasta + workspace + dados da iteração + vars de execução.
        let script_vars = |runtime: &HashMap<String, String>| {
            let mut v = inherited.variables.clone();
            v.extend(data.clone());
            v.extend(runtime.clone());
            v
        };

        let mut sreq = ScriptRequest {
            method: req.method.clone(),
            url: req.url.clone(),
            headers: req.headers.clone(),
            body: body_text(&req.body),
        };

        let request_name = req.name.clone();
        // pm.sendRequest usa a mesma configuração de rede da requisição.
        let script_opts = req.options.clone();
        let http = |call: &script::HttpCall| {
            let client = self
                .build_client(&script_opts, &call.url, false)
                .map_err(|e| e.to_string())?;
            script::send_blocking(client, call)
        };
        let host = script::Host {
            root: ws.as_ref().map(|w| w.root.as_path()),
            http: Some(&http),
        };
        let skipped = std::sync::atomic::AtomicBool::new(false);
        let run_scripts = |codes: &[String],
                           phase: Phase,
                           sreq: &mut ScriptRequest,
                           response: Option<&Response>,
                           env: &mut HashMap<String, String>,
                           runtime: &mut HashMap<String, String>,
                           env_changes: &mut IndexMap<String, Option<String>>,
                           var_changes: &mut IndexMap<String, Option<String>>,
                           out: &mut SendOutcome|
         -> Result<(), Error> {
            for code in codes {
                let vars = script_vars(runtime);
                let r = script::run_with(
                    code,
                    &ScriptInput {
                        phase,
                        request_name: &request_name,
                        request: sreq,
                        response,
                        env,
                        env_name: env_name.as_deref(),
                        vars: &vars,
                    },
                    &host,
                )?;
                if r.skip {
                    skipped.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                out.tests.extend(r.tests);
                out.logs.extend(r.logs);
                apply(env, &r.env);
                env_changes.extend(r.env);
                apply(runtime, &r.vars);
                var_changes.extend(r.vars);
                *sreq = r.request;
                if let Some(e) = r.error {
                    let which = if phase == Phase::Pre {
                        "pré-script"
                    } else {
                        "pós-script"
                    };
                    return Err(Error::Script(format!("{which}: {e}")));
                }
            }
            Ok(())
        };

        let pre_result = run_scripts(
            &pre,
            Phase::Pre,
            &mut sreq,
            None,
            &mut env,
            &mut runtime,
            &mut env_changes,
            &mut var_changes,
            out,
        );
        // Mudanças de ambiente e vars valem mesmo se o script falhar no meio.
        if let Err(e) = pre_result {
            self.commit_changes(ws.as_ref(), env_name.as_deref(), &env_changes, &var_changes)?;
            return Err(e);
        }
        if skipped.load(std::sync::atomic::Ordering::Relaxed) {
            out.logs
                .push("requisição pulada pelo pré-script (pm.execution.skipRequest)".into());
            return self.commit_changes(
                ws.as_ref(),
                env_name.as_deref(),
                &env_changes,
                &var_changes,
            );
        }

        // O pré-script pode ter mudado método, URL, headers e corpo.
        req.method = sreq.method.clone();
        req.url = sreq.url.clone();
        req.headers = sreq.headers.clone();
        if let Some(body) = &mut req.body {
            if body.json.is_some() {
                body.json = sreq.body.clone();
            } else if body.text.is_some() {
                body.text = sreq.body.clone();
            }
        } else if let Some(b) = &sreq.body {
            req.body = Some(Body {
                text: Some(b.clone()),
                ..Default::default()
            });
        }
        if let (Some(ws), Some(body)) = (&ws, &mut req.body) {
            absolutize_files(body, &ws.root);
        }

        // Ordem de prioridade: workspace < pasta < ambiente < dados do runner < vars de execução.
        let mut all_vars = inherited.variables.clone();
        all_vars.extend(env.clone());
        all_vars.extend(data.clone());
        all_vars.extend(runtime.clone());
        if let Ok(text) = serde_json::to_string(&req) {
            crate::vars::add_dynamic(&mut all_vars, &text);
        }

        // Autenticação: a da requisição, ou a herdada da pasta.
        let auth = match &req.auth {
            Some(a) if *a != crate::Auth::Inherit => Some(a.clone()),
            _ => inherited.auth.as_ref().map(|(a, _)| a.clone()),
        };
        let client = match self.client_for(&req.options, &resolve_vars(&req.url, &all_vars)) {
            Ok(c) => c,
            Err(e) => {
                self.commit_changes(ws.as_ref(), env_name.as_deref(), &env_changes, &var_changes)?;
                return Err(e);
            }
        };
        if let Some(auth) = auth
            && let Err(e) =
                crate::auth::apply(&client, &self.oauth, &auth, &mut req, &all_vars).await
        {
            self.commit_changes(ws.as_ref(), env_name.as_deref(), &env_changes, &var_changes)?;
            return Err(e);
        }

        out.sent = Some(SentRequest {
            method: req.method.trim().to_uppercase(),
            url: resolve_vars(req.url.trim(), &all_vars),
            headers: req
                .headers
                .iter()
                .filter(|(k, _)| !k.trim().is_empty())
                .map(|(k, v)| (resolve_vars(k, &all_vars), resolve_vars(v, &all_vars)))
                .collect(),
            body: body_text(&req.body).map(|b| resolve_vars(&b, &all_vars)),
        });

        let response = match crate::http::send(&client, &req, &all_vars).await {
            Ok(r) => r,
            Err(e) => {
                self.commit_changes(ws.as_ref(), env_name.as_deref(), &env_changes, &var_changes)?;
                return Err(e);
            }
        };
        out.response = Some(response.clone());

        let post_result = run_scripts(
            &post,
            Phase::Post,
            &mut sreq,
            Some(&response),
            &mut env,
            &mut runtime,
            &mut env_changes,
            &mut var_changes,
            out,
        );
        self.commit_changes(ws.as_ref(), env_name.as_deref(), &env_changes, &var_changes)?;
        post_result
    }

    /// Grava no arquivo do ambiente o que os scripts mudaram, e guarda as vars.
    /// Chave nova criada por script vai para o arquivo secreto (fora do git).
    fn commit_changes(
        &self,
        ws: Option<&Workspace>,
        env_name: Option<&str>,
        env_changes: &IndexMap<String, Option<String>>,
        var_changes: &IndexMap<String, Option<String>>,
    ) -> Result<(), Error> {
        if !var_changes.is_empty() {
            let mut st = self.state.write().unwrap();
            apply(&mut st.runtime_vars, var_changes);
        }
        if env_changes.is_empty() {
            return Ok(());
        }
        let (Some(ws), Some(name)) = (ws, env_name) else {
            return Ok(());
        };
        let mut env = ws.read_environment(name)?;
        for (k, v) in env_changes {
            match v {
                Some(value) => match env.variables.iter_mut().find(|e| &e.key == k) {
                    Some(e) => e.value = value.clone(),
                    None => env.variables.push(EnvVar {
                        key: k.clone(),
                        value: value.clone(),
                        secret: true,
                    }),
                },
                None => env.variables.retain(|e| &e.key != k),
            }
        }
        ws.write_environment(&env)?;
        self.emit(Event::EnvironmentsChanged {
            name: Some(name.into()),
        });
        Ok(())
    }

    // ---------- runner ----------

    /// Roda todas as requisições de uma pasta (ou uma só), em ordem, e devolve o relatório.
    /// `env` = `None` usa o ambiente ativo.
    pub async fn run(&self, target: &str, env: Option<String>) -> Result<RunReport, Error> {
        let opts = RunOptions {
            environment: env,
            ..Default::default()
        };
        self.run_inner(target, &opts, true).await
    }

    /// Runner com dados, iterações e atraso (ver [`RunOptions`]).
    pub async fn run_with(&self, target: &str, opts: &RunOptions) -> Result<RunReport, Error> {
        self.run_inner(target, opts, true).await
    }

    /// Schema GraphQL do endpoint da requisição, por introspecção (com os
    /// headers, a auth e as variáveis que ela usaria). Devolve o `data`.
    pub async fn graphql_schema(
        &self,
        path: Option<&str>,
        mut req: Request,
    ) -> Result<serde_json::Value, Error> {
        req.method = "POST".into();
        req.scripts = None;
        req.body = Some(Body {
            graphql: Some(crate::GraphQl {
                query: crate::graphql::INTROSPECTION.into(),
                ..Default::default()
            }),
            ..Default::default()
        });
        let o = self
            .execute(path, req, self.active_environment(), &HashMap::new())
            .await;
        if let Some(e) = o.error {
            return Err(Error::Other(e));
        }
        let res = o
            .response
            .ok_or_else(|| Error::Other("sem resposta".into()))?;
        let v: serde_json::Value = serde_json::from_str(&res.body).map_err(|_| {
            Error::Other(format!(
                "a resposta não é JSON (status {}): não parece GraphQL",
                res.status
            ))
        })?;
        match v.get("data").filter(|d| d.get("__schema").is_some()) {
            Some(d) => Ok(d.clone()),
            None => Err(Error::Other(match v.get("errors") {
                Some(e) => format!("o servidor recusou a introspecção: {e}"),
                None => format!("status {}: resposta sem __schema", res.status),
            })),
        }
    }

    /// Último relatório do runner (não conta os monitors).
    pub fn last_run(&self) -> Option<RunReport> {
        self.last_run.lock().unwrap().clone()
    }

    /// Grava o último relatório em `junit`, `html` ou `json`.
    pub fn export_run(&self, path: &Path, format: &str) -> Result<(), Error> {
        let r = self
            .last_run()
            .ok_or_else(|| Error::Other("nenhuma execução do runner ainda".into()))?;
        let text = match format {
            "junit" | "xml" => crate::report::junit(&r),
            "html" => crate::report::html(&r),
            "json" => serde_json::to_string_pretty(&r).unwrap_or_default(),
            f => {
                return Err(Error::Other(format!(
                    "formato desconhecido: {f} (junit, html ou json)"
                )));
            }
        };
        std::fs::write(path, text).map_err(|e| Error::io(path, e))
    }

    /// Como [`Session::run`], sem eventos de progresso (usado pelos monitors).
    pub(crate) async fn run_quiet(
        &self,
        target: &str,
        env: Option<String>,
    ) -> Result<RunReport, Error> {
        let opts = RunOptions {
            environment: env,
            ..Default::default()
        };
        self.run_inner(target, &opts, false).await
    }

    async fn run_inner(
        &self,
        target: &str,
        opts: &RunOptions,
        emit: bool,
    ) -> Result<RunReport, Error> {
        let ws = self.workspace()?;
        let paths = ws.requests_in(target)?;
        let env = opts
            .environment
            .clone()
            .or_else(|| self.active_environment());
        if let Some(n) = &env
            && !ws.list_environments()?.contains(n)
        {
            return Err(Error::NotFound(format!("ambiente {n}")));
        }
        let rows: Vec<HashMap<String, String>> = if opts.data.is_empty() {
            vec![HashMap::new(); opts.iterations.unwrap_or(1).max(1)]
        } else {
            opts.data.clone()
        };
        let total = paths.len() * rows.len();
        let start = Instant::now();
        if emit {
            self.emit(Event::RunStarted {
                target: target.into(),
                total,
            });
        }
        let mut items = Vec::new();
        'run: for (it, row) in rows.iter().enumerate() {
            for path in &paths {
                if !items.is_empty() && opts.delay_ms > 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(opts.delay_ms)).await;
                }
                let item = match ws.read_request(path) {
                    Ok(req) => {
                        let method = req.method.to_uppercase();
                        let o = self.execute(Some(path), req, env.clone(), row).await;
                        self.record_history(&o);
                        RunItem {
                            iteration: it,
                            path: path.clone(),
                            name: o.name.clone(),
                            method,
                            status: o.response.as_ref().map(|r| r.status),
                            elapsed_ms: o.response.as_ref().map(|r| r.elapsed_ms),
                            passed: o.passed(),
                            error: o.error,
                            tests: o.tests,
                        }
                    }
                    Err(e) => RunItem {
                        iteration: it,
                        path: path.clone(),
                        name: path.clone(),
                        method: "?".into(),
                        status: None,
                        elapsed_ms: None,
                        error: Some(e.to_string()),
                        tests: Vec::new(),
                        passed: false,
                    },
                };
                let failed = !item.passed;
                if emit {
                    self.emit(Event::RunProgress {
                        item: item.clone(),
                        done: items.len() + 1,
                        total,
                    });
                }
                items.push(item);
                if failed && opts.bail {
                    break 'run;
                }
            }
        }
        let tests = items.iter().map(|i| i.tests.len()).sum();
        let failed_tests = items
            .iter()
            .map(|i| i.tests.iter().filter(|t| !t.passed).count())
            .sum();
        let failed_requests = items.iter().filter(|i| !i.passed).count();
        let report = RunReport {
            target: target.into(),
            environment: env,
            iterations: rows.len(),
            requests: items.len(),
            failed_requests,
            tests,
            failed_tests,
            duration_ms: start.elapsed().as_millis() as u64,
            passed: failed_requests == 0,
            items,
        };
        if emit {
            *self.last_run.lock().unwrap() = Some(report.clone());
            self.emit(Event::RunFinished {
                report: report.clone(),
            });
        }
        Ok(report)
    }

    // ---------- histórico ----------

    /// Liga o histórico em SQLite neste arquivo.
    pub fn enable_history(&self, db: &Path) -> Result<(), Error> {
        *self.history.lock().unwrap() = Some(crate::history::History::open(db)?);
        Ok(())
    }

    fn record_history(&self, outcome: &SendOutcome) {
        let root = self.info().map(|i| i.root);
        if let Some(h) = self.history.lock().unwrap().as_ref() {
            // Histórico é auxiliar: erro ao gravar não atrapalha o envio.
            let _ = h.record(root.as_deref(), outcome);
        }
    }

    pub fn history(&self, limit: usize) -> Result<Vec<crate::history::HistoryEntry>, Error> {
        let root = self.info().map(|i| i.root);
        match self.history.lock().unwrap().as_ref() {
            Some(h) => h.list(root.as_deref(), limit),
            None => Ok(Vec::new()),
        }
    }

    // ---------- documentação ----------

    /// Documentação gerada de uma pasta ("" = tudo) ou requisição.
    pub fn docs(&self, target: &str) -> Result<crate::docs::Generated, Error> {
        crate::docs::generate(&self.workspace()?, target)
    }

    /// Grava a documentação: HTML (.html/.htm) ou Markdown (o resto).
    pub fn export_docs(&self, target: &str, file: &std::path::Path) -> Result<(), Error> {
        let g = self.docs(target)?;
        let html = file
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"));
        let out = if html {
            crate::docs::page(&g)
        } else {
            g.markdown
        };
        std::fs::write(file, out).map_err(|e| Error::io(file, e))
    }

    // ---------- git ----------

    fn ws_root(&self) -> Result<std::path::PathBuf, Error> {
        self.info()
            .map(|i| i.root)
            .ok_or_else(|| Error::Other("nenhum workspace aberto".into()))
    }

    pub fn git_status(&self) -> Result<crate::git::Status, Error> {
        Ok(crate::git::status(&self.ws_root()?))
    }

    /// Diff de um arquivo do workspace contra o último commit.
    pub fn git_diff(&self, file: &str) -> Result<Vec<crate::diff::Line>, Error> {
        crate::git::diff(&self.ws_root()?, file)
    }

    pub fn git_commit(&self, message: &str, files: &[String]) -> Result<String, Error> {
        let hash = crate::git::commit(&self.ws_root()?, message, files)?;
        self.emit(Event::GitChanged);
        Ok(hash)
    }

    pub fn git_init(&self) -> Result<(), Error> {
        crate::git::init(&self.ws_root()?)?;
        self.emit(Event::GitChanged);
        Ok(())
    }

    /// Compara duas respostas do histórico.
    pub fn compare_history(
        &self,
        a: i64,
        b: i64,
        sort_keys: bool,
    ) -> Result<crate::diff::Comparison, Error> {
        type Loaded = (String, Option<crate::http::Response>, Option<String>);
        let load = |id: i64| -> Result<Loaded, Error> {
            let v = self.history_item(id)?;
            let res = v
                .get("response")
                .filter(|r| !r.is_null())
                .map(|r| serde_json::from_value(r.clone()))
                .transpose()
                .map_err(|e| Error::Other(format!("histórico {id}: {e}")))?;
            let label = match v.get("environment").and_then(|e| e.as_str()) {
                Some(e) => format!("#{id} ({e})"),
                None => format!("#{id}"),
            };
            let err = v.get("error").and_then(|e| e.as_str()).map(String::from);
            Ok((label, res, err))
        };
        let (la, ra, ea) = load(a)?;
        let (lb, rb, eb) = load(b)?;
        Ok(crate::diff::compare(
            (&la, ra.as_ref(), ea.as_deref()),
            (&lb, rb.as_ref(), eb.as_deref()),
            sort_keys,
        ))
    }

    /// Manda a mesma requisição em dois ambientes e compara. As duas vão
    /// para o histórico.
    pub async fn compare_environments(
        &self,
        path: Option<&str>,
        req: Request,
        env_a: &str,
        env_b: &str,
        sort_keys: bool,
    ) -> Result<crate::diff::Comparison, Error> {
        let envs = self.workspace()?.list_environments()?;
        for e in [env_a, env_b] {
            if !envs.iter().any(|x| x == e) {
                return Err(Error::NotFound(format!("ambiente {e}")));
            }
        }
        let a = self
            .execute(path, req.clone(), Some(env_a.into()), &HashMap::new())
            .await;
        self.record_history(&a);
        let b = self
            .execute(path, req, Some(env_b.into()), &HashMap::new())
            .await;
        self.record_history(&b);
        Ok(crate::diff::compare(
            (env_a, a.response.as_ref(), a.error.as_deref()),
            (env_b, b.response.as_ref(), b.error.as_deref()),
            sort_keys,
        ))
    }

    pub fn history_item(&self, id: i64) -> Result<serde_json::Value, Error> {
        match self.history.lock().unwrap().as_ref() {
            Some(h) => h.get(id),
            None => Err(Error::NotFound(format!("histórico {id}"))),
        }
    }

    pub fn clear_history(&self) -> Result<(), Error> {
        let root = self.info().map(|i| i.root);
        if let Some(h) = self.history.lock().unwrap().as_ref() {
            h.clear(root.as_deref())?;
        }
        Ok(())
    }
}

fn apply(map: &mut HashMap<String, String>, changes: &IndexMap<String, Option<String>>) {
    for (k, v) in changes {
        match v {
            Some(v) => {
                map.insert(k.clone(), v.clone());
            }
            None => {
                map.remove(k);
            }
        }
    }
}

fn body_text(body: &Option<Body>) -> Option<String> {
    let b = body.as_ref()?;
    b.json.clone().or_else(|| b.text.clone())
}

fn absolutize_files(body: &mut Body, root: &Path) {
    if let Some(file) = &mut body.binary
        && !file.contains("{{")
        && Path::new(file).is_relative()
    {
        *file = root.join(&*file).display().to_string();
    }
    if let Some(parts) = &mut body.multipart {
        for part in parts.values_mut() {
            if let Part::File { file } = part
                && !file.contains("{{")
                && Path::new(file).is_relative()
            {
                *file = root.join(&*file).display().to_string();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Scripts;
    use crate::testutil::{echo_server, tempdir};

    fn session_with_ws() -> (Arc<Session>, Arc<Mutex<Vec<String>>>) {
        let s = Session::new();
        let events = Arc::new(Mutex::new(Vec::new()));
        let ev = events.clone();
        s.subscribe(Arc::new(move |e: &Event| {
            let name = serde_json::to_value(e).unwrap()["type"]
                .as_str()
                .unwrap()
                .to_string();
            ev.lock().unwrap().push(name);
        }));
        s.create_workspace(&tempdir("session"), "Teste").unwrap();
        (s, events)
    }

    fn env(name: &str, vars: &[(&str, &str, bool)]) -> Environment {
        Environment {
            name: name.into(),
            variables: vars
                .iter()
                .map(|(k, v, s)| EnvVar {
                    key: k.to_string(),
                    value: v.to_string(),
                    secret: *s,
                })
                .collect(),
        }
    }

    #[tokio::test]
    async fn ambiente_ativo_troca_variaveis() {
        let (s, events) = session_with_ws();
        let base = echo_server().await;
        s.save_environment(&env("dev", &[("base_url", &base, false)]))
            .unwrap();
        s.set_active_environment(Some("dev")).unwrap();
        let req = Request {
            name: "Lista".into(),
            url: "{{base_url}}/users".into(),
            ..Default::default()
        };
        let path = s.create_request("", &req).unwrap();
        let o = s.send_path(&path).await.unwrap();
        assert_eq!(o.error, None);
        assert_eq!(o.response.as_ref().unwrap().status, 200);
        assert_eq!(o.sent.unwrap().url, format!("{base}/users"));
        assert_eq!(o.environment.as_deref(), Some("dev"));
        let ev = events.lock().unwrap().clone();
        assert!(ev.contains(&"active_environment".to_string()));
        assert_eq!(ev.last().unwrap(), "request_sent");
        assert!(s.set_active_environment(Some("nao-existe")).is_err());
    }

    #[tokio::test]
    async fn auth_herdada_da_pasta_e_oauth2_com_cache() {
        let (s, _) = session_with_ws();
        let base = echo_server().await;
        s.save_environment(&env(
            "dev",
            &[("base_url", &base, false), ("segredo", "xyz", true)],
        ))
        .unwrap();
        s.set_active_environment(Some("dev")).unwrap();

        // Pasta com Bearer; a requisição herda.
        let api = s.create_folder("", "api").unwrap();
        let cfg = FolderConfig {
            auth: Some(crate::Auth::Bearer {
                token: "{{segredo}}".into(),
            }),
            ..Default::default()
        };
        s.save_folder_config(&api, &cfg).unwrap();
        let get = |name: &str, auth: Option<crate::Auth>| Request {
            name: name.into(),
            url: "{{base_url}}/eco".into(),
            auth,
            ..Default::default()
        };
        let p = s.create_request(&api, &get("herda", None)).unwrap();
        let o = s.send_path(&p).await.unwrap();
        let echo: serde_json::Value = serde_json::from_str(&o.response.unwrap().body).unwrap();
        assert_eq!(echo["headers"]["authorization"], "Bearer xyz");

        // "Sem autenticação" ganha da pasta.
        let p = s
            .create_request(&api, &get("sem", Some(crate::Auth::None)))
            .unwrap();
        let o = s.send_path(&p).await.unwrap();
        let echo: serde_json::Value = serde_json::from_str(&o.response.unwrap().body).unwrap();
        assert!(echo["headers"].get("authorization").is_none());

        // OAuth 2: pede o token uma vez e reaproveita.
        let oauth = crate::Auth::Oauth2 {
            grant: crate::OAuthGrant::ClientCredentials,
            token_url: "{{base_url}}/token".into(),
            client_id: "app".into(),
            client_secret: "{{segredo}}".into(),
            scope: "ler".into(),
            username: String::new(),
            password: String::new(),
            auth_url: String::new(),
            redirect_uri: String::new(),
        };
        let p = s.create_request(&api, &get("oauth", Some(oauth))).unwrap();
        let first = s.send_path(&p).await.unwrap();
        let second = s.send_path(&p).await.unwrap();
        let auth_of = |o: &SendOutcome| {
            let v: serde_json::Value =
                serde_json::from_str(&o.response.as_ref().unwrap().body).unwrap();
            v["headers"]["authorization"].as_str().unwrap().to_string()
        };
        assert!(auth_of(&first).starts_with("Bearer tk-"));
        assert_eq!(auth_of(&first), auth_of(&second));
        s.clear_oauth_tokens();
        let third = s.send_path(&p).await.unwrap();
        assert_ne!(auth_of(&first), auth_of(&third));
    }

    #[tokio::test]
    async fn aws_herdada_da_pasta_e_corpo_binario_relativo() {
        let (s, _) = session_with_ws();
        let base = echo_server().await;
        s.save_environment(&env(
            "dev",
            &[("base_url", &base, false), ("sk", "segredo", true)],
        ))
        .unwrap();
        s.set_active_environment(Some("dev")).unwrap();
        let root = s.workspace().unwrap().root.clone();
        std::fs::create_dir_all(root.join("dados")).unwrap();
        std::fs::write(root.join("dados/a.json"), br#"{"ok":1}"#).unwrap();
        let api = s.create_folder("", "aws").unwrap();
        let cfg = FolderConfig {
            auth: Some(crate::Auth::AwsV4 {
                access_key: "AKID".into(),
                secret_key: "{{sk}}".into(),
                region: "us-east-1".into(),
                service: "execute-api".into(),
                session_token: String::new(),
            }),
            ..Default::default()
        };
        s.save_folder_config(&api, &cfg).unwrap();
        let req = Request {
            name: "up".into(),
            method: "PUT".into(),
            url: "{{base_url}}/eco".into(),
            body: Some(Body {
                binary: Some("dados/a.json".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let p = s.create_request(&api, &req).unwrap();
        let o = s.send_path(&p).await.unwrap();
        assert_eq!(o.error, None);
        let echo: serde_json::Value = serde_json::from_str(&o.response.unwrap().body).unwrap();
        let auth = echo["headers"]["authorization"].as_str().unwrap();
        assert!(
            auth.starts_with("AWS4-HMAC-SHA256 Credential=AKID/")
                && auth.contains("/us-east-1/execute-api/aws4_request")
                && auth.contains("SignedHeaders=content-type;host;x-amz-date,"),
            "{auth}"
        );
        assert_eq!(echo["headers"]["content-type"], "application/json");
        assert_eq!(echo["body"], r#"{"ok":1}"#);

        let code = s.generate_code(Some(&p), req, "curl").await.unwrap();
        assert!(
            code.contains("--aws-sigv4 aws:amz:us-east-1:execute-api")
                && code.contains("--user AKID:segredo")
                && code.contains("--data-binary @dados/a.json"),
            "{code}"
        );
    }

    #[tokio::test]
    async fn gera_codigo_com_ambiente_pasta_e_auth() {
        let (s, _) = session_with_ws();
        s.save_environment(&env(
            "dev",
            &[
                ("base_url", "https://api.x.com", false),
                ("tok", "abc", true),
            ],
        ))
        .unwrap();
        s.set_active_environment(Some("dev")).unwrap();
        let api = s.create_folder("", "api").unwrap();
        let mut cfg = FolderConfig {
            auth: Some(crate::Auth::Bearer {
                token: "{{tok}}".into(),
            }),
            ..Default::default()
        };
        cfg.headers.insert("X-App".into(), "raven".into());
        s.save_folder_config(&api, &cfg).unwrap();
        let req = Request {
            name: "u".into(),
            url: "{{base_url}}/u?id={{$uuid}}".into(),
            ..Default::default()
        };
        let p = s.create_request(&api, &req).unwrap();
        let code = s.generate_code(Some(&p), req, "curl").await.unwrap();
        assert!(code.starts_with("curl 'https://api.x.com/u?id="), "{code}");
        assert!(
            code.contains("-H 'X-App: raven'") && code.contains("-H 'Authorization: Bearer abc'"),
            "{code}"
        );
        assert!(!code.contains("{{"), "{code}");
    }

    #[tokio::test]
    async fn cookies_e_redirecionamento() {
        let (s, _) = session_with_ws();
        let base = echo_server().await;
        let get = |url: String, options: crate::RequestOptions| Request {
            url,
            options,
            ..Default::default()
        };
        let o = s
            .send(
                None,
                get(format!("{base}/set-cookie/sessao=abc"), Default::default()),
            )
            .await;
        assert_eq!(o.error, None);
        assert_eq!(s.cookies().len(), 1);
        let o = s
            .send(None, get(format!("{base}/eco"), Default::default()))
            .await;
        let echo: serde_json::Value = serde_json::from_str(&o.response.unwrap().body).unwrap();
        assert_eq!(echo["headers"]["cookie"], "sessao=abc");
        assert_eq!(s.delete_cookies(None, None), 1);

        // Segue o redirecionamento por padrão; com follow_redirects=false, não.
        let o = s
            .send(None, get(format!("{base}/redirect"), Default::default()))
            .await;
        assert_eq!(o.response.unwrap().status, 200);
        let no = crate::RequestOptions {
            follow_redirects: Some(false),
            ..Default::default()
        };
        let o = s.send(None, get(format!("{base}/redirect"), no)).await;
        assert_eq!(o.response.unwrap().status, 302);
    }

    #[tokio::test]
    async fn runner_com_dados_e_bail() {
        let (s, _) = session_with_ws();
        let base = echo_server().await;
        s.save_environment(&env(
            "dev",
            &[("base_url", &base, false), ("id", "env", false)],
        ))
        .unwrap();
        s.set_active_environment(Some("dev")).unwrap();
        let req = Request {
            name: "Usuário".into(),
            url: "{{base_url}}/users/{{id}}".into(),
            scripts: Some(Scripts {
                post: Some(r#"test("é o id da linha", () => expect(res.json().path).toBe("/users/" + vars.get("id")));"#.into()),
                pre: None,
            }),
            ..Default::default()
        };
        s.create_request("", &req).unwrap();
        let data = crate::data::parse("id\n7\n8\n").unwrap();
        let opts = RunOptions {
            data,
            ..Default::default()
        };
        let r = s.run_with("", &opts).await.unwrap();
        assert_eq!(
            (r.iterations, r.requests, r.failed_tests),
            (2, 2, 0),
            "{r:?}"
        );
        assert_eq!(r.items[1].iteration, 1);

        // bail: para na primeira falha (status 500 de propósito).
        s.create_request(
            "",
            &Request {
                name: "Zzz quebra".into(),
                url: "{{base_url}}/status/500".into(),
                scripts: Some(Scripts {
                    post: Some("test('200', () => expect(res.status).toBe(200));".into()),
                    pre: None,
                }),
                ..Default::default()
            },
        )
        .unwrap();
        let opts = RunOptions {
            data: crate::data::parse("id\n1\n2\n3\n").unwrap(),
            bail: true,
            ..Default::default()
        };
        let r = s.run_with("", &opts).await.unwrap();
        assert_eq!(r.requests, 2, "parou na primeira falha");
        assert!(!r.passed);
    }

    #[tokio::test]
    async fn graphql_vira_json_e_introspeccao() {
        let (s, _) = session_with_ws();
        let base = echo_server().await;
        s.save_environment(&env("dev", &[("id", "7", false)]))
            .unwrap();
        s.set_active_environment(Some("dev")).unwrap();
        let req = Request {
            method: "POST".into(),
            url: format!("{base}/graphql"),
            body: Some(Body {
                graphql: Some(crate::GraphQl {
                    query: "query U($id: ID!) { user(id: $id) { nome } }".into(),
                    variables: r#"{"id": "{{id}}"}"#.into(),
                    operation_name: None,
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let o = s.send(None, req.clone()).await;
        let echo: serde_json::Value = serde_json::from_str(&o.response.unwrap().body).unwrap();
        let sent: serde_json::Value = serde_json::from_str(echo["body"].as_str().unwrap()).unwrap();
        assert_eq!(sent["variables"]["id"], "7");
        assert!(sent["query"].as_str().unwrap().starts_with("query U"));
        assert_eq!(echo["headers"]["content-type"], "application/json");

        let schema = s.graphql_schema(None, req).await.unwrap();
        assert!(crate::graphql::sdl(&schema).contains("ping: String"));
        let bad = Request {
            url: format!("{base}/eco"),
            ..Default::default()
        };
        assert!(s.graphql_schema(None, bad).await.is_err());
    }

    async fn wait_for(s: &Session, id: &str, n: usize) -> Vec<crate::stream::Message> {
        for _ in 0..100 {
            let m = s.stream_messages(id, 0).unwrap();
            if m.len() >= n {
                return m;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        s.stream_messages(id, 0).unwrap()
    }

    #[tokio::test]
    async fn websocket_manda_e_recebe() {
        let (s, _) = session_with_ws();
        let base = crate::testutil::ws_echo_server().await;
        let got = Arc::new(Mutex::new(0));
        let g = got.clone();
        s.subscribe(Arc::new(move |e| {
            if matches!(e, Event::StreamMessage { .. }) {
                *g.lock().unwrap() += 1;
            }
        }));
        let info = s
            .stream_open(
                None,
                Request {
                    url: format!("{base}/chat"),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(info.kind, crate::stream::Kind::Ws);
        // Conectando, Conectado, bem-vindo
        let m = wait_for(&s, &info.id, 3).await;
        assert_eq!(m[2].data, "bem-vindo", "{m:?}");
        assert!(s.stream_info(&info.id).unwrap().open);
        s.stream_send(&info.id, "olá").unwrap();
        let m = wait_for(&s, &info.id, 5).await;
        assert_eq!(
            (m[3].dir, m[4].dir),
            (crate::stream::Dir::Out, crate::stream::Dir::In)
        );
        assert_eq!(m[4].data, "eco: olá");
        assert_eq!(s.stream_messages(&info.id, 4).unwrap().len(), 1);
        assert!(*got.lock().unwrap() >= 5);
        assert!(s.stream_close(&info.id));
        assert!(s.stream_send(&info.id, "x").is_err());
    }

    #[tokio::test]
    async fn sse_recebe_eventos_com_auth() {
        let (s, _) = session_with_ws();
        let base = echo_server().await;
        let req = Request {
            method: "SSE".into(),
            url: format!("{base}/sse"),
            auth: Some(crate::Auth::Bearer {
                token: "abc".into(),
            }),
            ..Default::default()
        };
        let info = s.stream_open(Some("eventos.yaml"), req).await.unwrap();
        assert_eq!(info.id, "eventos.yaml");
        let m = wait_for(&s, &info.id, 5).await;
        let ins: Vec<_> = m
            .iter()
            .filter(|m| m.dir == crate::stream::Dir::In)
            .collect();
        assert_eq!(ins.len(), 2, "{m:?}");
        assert_eq!(ins[0].event.as_deref(), Some("oi"));
        assert_eq!(ins[0].data, "Bearer abc");
        assert_eq!(ins[1].data, "dois");
        assert!(s.stream_send(&info.id, "x").is_err(), "SSE não manda");
    }

    #[tokio::test]
    async fn certificado_de_cliente_mtls() {
        use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
        use rustls_pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio_rustls::rustls;

        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let ca_key = KeyPair::generate().unwrap();
        let mut ca_params = CertificateParams::new(Vec::<String>::new()).unwrap();
        ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let ca = ca_params.self_signed(&ca_key).unwrap();
        let issuer = Issuer::new(ca_params, ca_key);
        let srv_key = KeyPair::generate().unwrap();
        let srv = CertificateParams::new(vec!["localhost".to_string()])
            .unwrap()
            .signed_by(&srv_key, &issuer)
            .unwrap();
        let cli_key = KeyPair::generate().unwrap();
        let cli = CertificateParams::new(vec!["cliente".to_string()])
            .unwrap()
            .signed_by(&cli_key, &issuer)
            .unwrap();

        // Servidor que exige certificado de cliente assinado pela CA.
        let mut roots = rustls::RootCertStore::empty();
        roots.add(ca.der().clone()).unwrap();
        let verifier = rustls::server::WebPkiClientVerifier::builder(Arc::new(roots))
            .build()
            .unwrap();
        let config = rustls::ServerConfig::builder()
            .with_client_cert_verifier(verifier)
            .with_single_cert(
                vec![CertificateDer::from(srv.der().to_vec())],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(srv_key.serialize_der())),
            )
            .unwrap();
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let (tcp, _) = listener.accept().await.unwrap();
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    let Ok(mut tls) = acceptor.accept(tcp).await else {
                        return;
                    };
                    let mut buf = [0u8; 4096];
                    let _ = tls.read(&mut buf).await;
                    let _ = tls
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                        )
                        .await;
                    let _ = tls.shutdown().await;
                });
            }
        });

        let (s, _) = session_with_ws();
        let root = s.info().unwrap().root;
        std::fs::create_dir_all(root.join("certs")).unwrap();
        std::fs::write(root.join("certs/ca.pem"), ca.pem()).unwrap();
        std::fs::write(root.join("certs/cliente.pem"), cli.pem()).unwrap();
        std::fs::write(root.join("certs/cliente.key"), cli_key.serialize_pem()).unwrap();
        let req = Request {
            url: format!("https://localhost:{port}/"),
            ..Default::default()
        };
        let mut net = crate::workspace::NetworkConfig {
            ca_cert: "certs/ca.pem".into(),
            ..Default::default()
        };
        s.set_network(net.clone()).unwrap();
        let sem = s.execute(None, req.clone(), None, &HashMap::new()).await;
        assert!(sem.response.is_none(), "sem certificado o servidor recusa");

        net.certificates.push(crate::ClientCert {
            host: "*.nada.com".into(),
            cert: "certs/cliente.pem".into(),
            key: "certs/cliente.key".into(),
        });
        net.certificates.push(crate::ClientCert {
            host: format!("localhost:{port}"),
            cert: "certs/cliente.pem".into(),
            key: "certs/cliente.key".into(),
        });
        s.set_network(net).unwrap();
        let com = s.execute(None, req, None, &HashMap::new()).await;
        assert_eq!(com.response.map(|r| r.status), Some(200), "{:?}", com.error);

        let c = crate::ClientCert {
            host: "*.exemplo.com".into(),
            ..Default::default()
        };
        assert!(c.matches("api.exemplo.com", Some(443)) && !c.matches("exemplo.com", None));
    }

    #[tokio::test]
    async fn compara_ambientes_e_historico() {
        let (s, _) = session_with_ws();
        s.enable_history(&crate::testutil::tempdir("cmp").join("h.db"))
            .unwrap();
        let base = echo_server().await;
        s.save_environment(&env(
            "dev",
            &[("base_url", &base, false), ("v", "1", false)],
        ))
        .unwrap();
        s.save_environment(&env(
            "prod",
            &[("base_url", &base, false), ("v", "2", false)],
        ))
        .unwrap();
        let req = Request {
            url: "{{base_url}}/versao/{{v}}".into(),
            ..Default::default()
        };
        let c = s
            .compare_environments(None, req, "dev", "prod", true)
            .await
            .unwrap();
        assert!(!c.same);
        assert_eq!((c.a.label.as_str(), c.b.label.as_str()), ("dev", "prod"));
        assert!(
            c.body
                .iter()
                .any(|l| l.op == crate::diff::Op::Add && l.text.contains("/versao/2"))
        );
        let h = s.history(10).unwrap();
        assert_eq!(h.len(), 2);
        let again = s.compare_history(h[1].id, h[0].id, true).unwrap();
        assert_eq!((again.added, again.removed), (c.added, c.removed));
        assert!(again.a.label.contains("dev"));
        assert!(
            s.compare_environments(None, Request::default(), "dev", "nada", true)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn login_guarda_token_e_proxima_usa() {
        let (s, _) = session_with_ws();
        let base = echo_server().await;
        s.save_environment(&env("dev", &[("base_url", &base, false)]))
            .unwrap();
        s.set_active_environment(Some("dev")).unwrap();

        // Pasta "api" com header de auth herdado.
        let api = s.create_folder("", "api").unwrap();
        let mut cfg = FolderConfig::default();
        cfg.headers
            .insert("Authorization".into(), "Bearer {{token}}".into());
        s.save_folder_config(&api, &cfg).unwrap();

        let login = Request {
            name: "1 Login".into(),
            method: "POST".into(),
            url: "{{base_url}}/login".into(),
            body: Some(Body {
                json: Some(r#"{"user":"ana"}"#.into()),
                ..Default::default()
            }),
            scripts: Some(Scripts {
                pre: None,
                post: Some(
                    r#"expect(res.status).toBe(200);
                       env.set("token", "tok-" + JSON.parse(res.json().body).user);"#
                        .into(),
                ),
            }),
            ..Default::default()
        };
        let me = Request {
            name: "2 Eu".into(),
            url: "{{base_url}}/me".into(),
            scripts: Some(Scripts {
                pre: Some(r#"req.setHeader("X-Trace", "t1");"#.into()),
                post: Some(
                    r#"test("mandou o token", () => {
                         expect(res.json().headers.authorization).toBe("Bearer tok-ana");
                         expect(res.json().headers["x-trace"]).toBe("t1");
                       });"#
                        .into(),
                ),
            }),
            ..Default::default()
        };
        s.create_request(&api, &login).unwrap();
        s.create_request(&api, &me).unwrap();

        let report = s.run(&api, None).await.unwrap();
        assert!(report.passed, "{report:#?}");
        assert_eq!(
            (report.requests, report.tests, report.failed_tests),
            (2, 2, 0)
        );

        // Token novo vai para o arquivo secreto.
        let e = s.read_environment("dev").unwrap();
        let tok = e.variables.iter().find(|v| v.key == "token").unwrap();
        assert_eq!((tok.value.as_str(), tok.secret), ("tok-ana", true));
    }

    #[tokio::test]
    async fn relatorio_aponta_falhas() {
        let (s, events) = session_with_ws();
        let base = echo_server().await;
        let ok = Request {
            name: "a".into(),
            url: format!("{base}/status/200"),
            scripts: Some(Scripts {
                post: Some("expect(res.status).toBe(200)".into()),
                pre: None,
            }),
            ..Default::default()
        };
        let bad = Request {
            name: "b".into(),
            url: format!("{base}/status/500"),
            scripts: Some(Scripts {
                post: Some("expect(res.status).toBe(200)".into()),
                pre: None,
            }),
            ..Default::default()
        };
        let broken = Request {
            name: "c".into(),
            url: "http://127.0.0.1:1/nada".into(),
            ..Default::default()
        };
        for r in [&ok, &bad, &broken] {
            s.create_request("", r).unwrap();
        }
        let report = s.run("", None).await.unwrap();
        assert!(!report.passed);
        assert_eq!(report.failed_requests, 2);
        assert_eq!(report.failed_tests, 1);
        assert!(
            report.items[2]
                .error
                .as_ref()
                .unwrap()
                .contains("falha na requisição")
        );
        let ev = events.lock().unwrap();
        assert_eq!(ev.iter().filter(|e| *e == "run_progress").count(), 3);
        assert_eq!(ev.last().unwrap(), "run_finished");
    }

    #[tokio::test]
    async fn erro_no_pre_script_nao_envia() {
        let (s, _) = session_with_ws();
        let req = Request {
            url: "http://127.0.0.1:1".into(),
            scripts: Some(Scripts {
                pre: Some("vars.set('a', 1); throw new Error('parou')".into()),
                post: None,
            }),
            ..Default::default()
        };
        let o = s.send(None, req).await;
        assert!(o.response.is_none());
        assert!(o.error.unwrap().contains("pré-script: parou"));
        assert_eq!(s.runtime_vars()["a"], "1");
    }

    #[tokio::test]
    async fn pre_script_com_pacote_send_request_e_skip() {
        let (s, _) = session_with_ws();
        let root = s.workspace().unwrap().root;
        std::fs::create_dir_all(root.join("packages")).unwrap();
        std::fs::write(
            root.join("packages/auth.js"),
            r#"module.exports = { login(cb) {
                 pm.sendRequest("http://127.0.0.1:1/token", (err) => {
                   pm.collectionVariables.set("erro", err ? "sim" : "não");
                   cb();
                 });
               } };"#,
        )
        .unwrap();
        let req = Request {
            url: "http://127.0.0.1:1".into(),
            scripts: Some(Scripts {
                pre: Some(
                    "pm.require('@time/auth').login(() => pm.execution.skipRequest());".into(),
                ),
                post: None,
            }),
            ..Default::default()
        };
        let o = s.send(None, req).await;
        assert_eq!(o.error, None);
        assert!(o.response.is_none());
        assert!(
            o.logs.iter().any(|l| l.contains("skipRequest")),
            "{:?}",
            o.logs
        );
        assert_eq!(s.runtime_vars()["erro"], "sim");
    }

    #[tokio::test]
    async fn requisicao_avulsa_sem_workspace() {
        let s = Session::new();
        let base = echo_server().await;
        let o = s
            .send(
                None,
                Request {
                    url: format!("{base}/x"),
                    ..Default::default()
                },
            )
            .await;
        assert_eq!(o.response.unwrap().status, 200);
        assert!(s.tree().is_err());
    }
}
