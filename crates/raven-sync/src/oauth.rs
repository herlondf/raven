//! Login com Google para um app desktop: o navegador do sistema, um
//! redirecionamento para uma porta local (loopback), PKCE (S256) e
//! conferência do `state`.
//! <https://developers.google.com/identity/protocols/oauth2/native-app>

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::crypto::{base64url, random};
use crate::error::{Result, SyncError};
use crate::http::{self, decode, encode};

/// O perfil e a pasta de app oculta do Drive, nada mais.
pub const SCOPES: &str = "openid email profile https://www.googleapis.com/auth/drive.appdata";
/// O escopo que deixa o Raven guardar seu arquivo no Drive.
pub const DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata";
/// Quanto tempo o login espera o navegador voltar.
pub const TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// O cliente OAuth do app ("Desktop app" no Google Cloud). O Google chama
/// a segunda parte de segredo, mas um app desktop não consegue guardá-lo;
/// a proteção vem do PKCE e do redirecionamento local.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Client {
    pub id: String,
    pub secret: String,
}

impl Client {
    /// O cliente embutido na compilação (`RAVEN_GOOGLE_CLIENT_ID` e
    /// `RAVEN_GOOGLE_CLIENT_SECRET`); vazio quando não foi definido.
    pub fn built_in() -> Self {
        Self {
            id: option_env!("RAVEN_GOOGLE_CLIENT_ID")
                .unwrap_or_default()
                .to_owned(),
            secret: option_env!("RAVEN_GOOGLE_CLIENT_SECRET")
                .unwrap_or_default()
                .to_owned(),
        }
    }

    /// O cliente dado em tempo de execução (configurações) ou, se o id
    /// estiver vazio, o embutido.
    pub fn resolve(id: Option<&str>, secret: Option<&str>) -> Self {
        match id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => Self {
                id: id.to_owned(),
                secret: secret.unwrap_or_default().trim().to_owned(),
            },
            None => Self::built_in(),
        }
    }

    pub fn is_set(&self) -> bool {
        !self.id.trim().is_empty()
    }
}

/// Para onde vão os pedidos (servidores de teste trocam os do Google).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub auth: String,
    pub token: String,
    pub revoke: String,
    pub userinfo: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token: "https://oauth2.googleapis.com/token".into(),
            revoke: "https://oauth2.googleapis.com/revoke".into(),
            userinfo: "https://openidconnect.googleapis.com/v1/userinfo".into(),
        }
    }
}

/// Proof Key for Code Exchange: o verificador fica aqui, o hash dele vai
/// na URL do navegador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

impl Pkce {
    pub fn new() -> Self {
        Self::from_verifier(base64url(&random::<32>()))
    }

    pub fn from_verifier(verifier: String) -> Self {
        let challenge = base64url(&Sha256::digest(verifier.as_bytes()));
        Self {
            verifier,
            challenge,
        }
    }
}

impl Default for Pkce {
    fn default() -> Self {
        Self::new()
    }
}

/// O endereço da página do navegador que pede ao usuário para liberar o Raven.
pub fn auth_url(
    ep: &Endpoints,
    client: &Client,
    redirect: &str,
    pkce: &Pkce,
    state: &str,
) -> String {
    let params = [
        ("client_id", client.id.as_str()),
        ("redirect_uri", redirect),
        ("response_type", "code"),
        ("scope", SCOPES),
        ("code_challenge", pkce.challenge.as_str()),
        ("code_challenge_method", "S256"),
        ("state", state),
        // Um refresh token, pedido de novo para o Google mandar sempre.
        ("access_type", "offline"),
        ("prompt", "consent"),
    ];
    let query: Vec<String> = params
        .iter()
        .map(|(k, v)| format!("{k}={}", encode(v)))
        .collect();
    format!("{}?{}", ep.auth, query.join("&"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tokens {
    pub access: String,
    /// Vem no primeiro login; a renovação mantém o antigo.
    pub refresh: Option<String>,
    pub expires_in: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UserInfo {
    pub email: String,
    pub name: String,
    pub picture: Option<String>,
}

/// O resultado de um login: a conta e o refresh token (guarde-o selado
/// com a chave local, veja [`crate::crypto::seal_text`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedIn {
    pub email: String,
    pub name: String,
    pub picture: Option<String>,
    pub refresh_token: String,
}

/// Faz o login inteiro: abre a porta local, chama `open_url` com a página
/// do Google e espera o navegador voltar (até `cancel` ou `timeout`).
/// Bloqueia: rode fora da thread da UI.
pub fn sign_in(
    endpoints: &Endpoints,
    client: &Client,
    open_url: &dyn Fn(&str),
    cancel: &AtomicBool,
    timeout: Duration,
) -> Result<SignedIn> {
    let login = Login::start(endpoints.clone(), client.clone())?;
    open_url(&login.url);
    login.finish(cancel, timeout)
}

/// Um login esperando o navegador: abra [`Login::url`] e chame
/// [`Login::finish`] numa thread de fundo.
pub struct Login {
    listener: TcpListener,
    pub url: String,
    redirect: String,
    state: String,
    pkce: Pkce,
    client: Client,
    endpoints: Endpoints,
}

impl Login {
    /// Abre uma porta local para o redirecionamento.
    pub fn start(endpoints: Endpoints, client: Client) -> Result<Self> {
        if !client.is_set() {
            return Err(SyncError::SemCliente);
        }
        let io = |e: std::io::Error| SyncError::Login(e.to_string());
        let listener = TcpListener::bind("127.0.0.1:0").map_err(io)?;
        let port = listener.local_addr().map_err(io)?.port();
        let redirect = format!("http://127.0.0.1:{port}");
        let pkce = Pkce::new();
        let state = base64url(&random::<16>());
        let url = auth_url(&endpoints, &client, &redirect, &pkce, &state);
        Ok(Self {
            listener,
            url,
            redirect,
            state,
            pkce,
            client,
            endpoints,
        })
    }

    /// Espera o navegador voltar, troca o código por tokens e lê o perfil.
    pub fn finish(self, cancel: &AtomicBool, timeout: Duration) -> Result<SignedIn> {
        let code = wait_for_code(&self.listener, &self.state, cancel, timeout)?;
        let tokens = exchange(
            &self.endpoints,
            &self.client,
            &code,
            &self.pkce.verifier,
            &self.redirect,
        )?;
        let Some(refresh_token) = tokens.refresh else {
            return Err(SyncError::SemRefreshToken);
        };
        let user = user_info(&self.endpoints, &tokens.access)?;
        Ok(SignedIn {
            email: user.email,
            name: user.name,
            picture: user.picture,
            refresh_token,
        })
    }
}

/// Atende o redirecionamento: confere o `state` e devolve o código.
pub fn wait_for_code(
    listener: &TcpListener,
    state: &str,
    cancel: &AtomicBool,
    timeout: Duration,
) -> Result<String> {
    listener
        .set_nonblocking(true)
        .map_err(|e| SyncError::Login(e.to_string()))?;
    let started = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(SyncError::Cancelado);
        }
        if started.elapsed() > timeout {
            return Err(SyncError::TempoEsgotado);
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(result) = answer(stream, state) {
                    return result;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(SyncError::Login(e.to_string())),
        }
    }
}

/// Lê um pedido; `None` para pedidos que não são o redirecionamento (como
/// o navegador pedindo `/favicon.ico`), que recebem 404.
fn answer(mut stream: TcpStream, state: &str) -> Option<Result<String>> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut line = String::new();
    BufReader::new(stream.try_clone().ok()?)
        .read_line(&mut line)
        .ok()?;
    let target = line.split_whitespace().nth(1).unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/" || query.is_empty() {
        reply(&mut stream, 404, "Página não encontrada.");
        return None;
    }
    let params: Vec<(String, String)> = query
        .split('&')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .collect();
    let get = |name: &str| {
        params
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    let result = if get("state").as_deref() != Some(state) {
        Err(SyncError::EstadoInvalido)
    } else if let Some(e) = get("error") {
        Err(if e == "access_denied" {
            SyncError::Cancelado
        } else {
            SyncError::Login(e)
        })
    } else {
        get("code").ok_or_else(|| SyncError::Login("a resposta veio sem código".into()))
    };
    let page = match &result {
        Ok(_) => "Pronto, você entrou na conta Google. Pode voltar ao Raven e fechar esta aba.",
        Err(_) => "Não foi possível entrar. Volte ao Raven para ver o motivo.",
    };
    reply(&mut stream, 200, page);
    Some(result)
}

fn reply(stream: &mut TcpStream, status: u16, text: &str) {
    let body = format!(
        "<!doctype html><html lang=pt-BR><meta charset=utf-8><title>Raven</title>\
         <body style=\"font-family:sans-serif;margin:3em\"><p>{text}</p></body></html>"
    );
    let reason = if status == 200 { "OK" } else { "Not Found" };
    let _ = write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn tokens_from(body: &Value) -> Result<Tokens> {
    let access = body
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or(SyncError::RespostaInvalida)?
        .to_owned();
    Ok(Tokens {
        access,
        refresh: body
            .get("refresh_token")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        expires_in: body.get("expires_in").and_then(Value::as_u64).unwrap_or(0),
    })
}

/// Troca o código do navegador por tokens. Sem o escopo do Drive, revoga o
/// acesso e devolve [`SyncError::SemDrive`].
pub fn exchange(
    ep: &Endpoints,
    client: &Client,
    code: &str,
    verifier: &str,
    redirect: &str,
) -> Result<Tokens> {
    let body = http::form(
        &ep.token,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", redirect),
            ("client_id", &client.id),
            ("client_secret", &client.secret),
        ],
    )?
    .checked()?
    .json()?;
    let t = tokens_from(&body)?;
    // O Google diz quais escopos liberou; sem o Drive, não há sincronização.
    let granted = body.get("scope").and_then(Value::as_str);
    if granted.is_some_and(|g| !g.split(' ').any(|s| s == DRIVE_SCOPE)) {
        let _ = revoke(ep, &t.access);
        return Err(SyncError::SemDrive);
    }
    Ok(t)
}

/// Tokens novos a partir do refresh token.
pub fn refresh(ep: &Endpoints, client: &Client, refresh_token: &str) -> Result<Tokens> {
    let body = http::form(
        &ep.token,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", &client.id),
            ("client_secret", &client.secret),
        ],
    )?
    .checked()?
    .json()?;
    tokens_from(&body)
}

/// Um access token novo a partir do refresh token.
pub fn access_token(ep: &Endpoints, client: &Client, refresh_token: &str) -> Result<String> {
    refresh(ep, client, refresh_token).map(|t| t.access)
}

/// Encerra o acesso do Raven à conta (o refresh token e seus access tokens).
pub fn revoke(ep: &Endpoints, token: &str) -> Result<()> {
    http::form(&ep.revoke, &[("token", token)])?
        .checked()
        .map(drop)
}

pub fn user_info(ep: &Endpoints, access: &str) -> Result<UserInfo> {
    let body = http::get(&ep.userinfo, access)?.checked()?.json()?;
    let text = |k: &str| {
        body.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let picture = text("picture");
    Ok(UserInfo {
        email: text("email"),
        name: text("name"),
        picture: (!picture.is_empty()).then_some(picture),
    })
}
