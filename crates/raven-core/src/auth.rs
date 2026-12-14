//! Aplica a autenticação (`Auth`) na requisição, já com as variáveis resolvidas.
//! O token do OAuth 2 é pedido ao servidor e guardado até perto de expirar.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::{ApiKeyIn, Auth, Error, OAuthGrant, Request, resolve_vars};

/// Redirect padrão do authorization code.
pub const DEFAULT_REDIRECT: &str = "http://127.0.0.1:7779/callback";
/// Quanto esperar o login no navegador.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

/// Abre a página de login (na tela: o navegador do sistema).
pub type Opener = Arc<dyn Fn(&str) + Send + Sync>;

struct Token {
    access: String,
    expires: Instant,
    refresh: Option<String>,
}

/// Tokens OAuth 2 já obtidos, por (URL do token, client id, escopo, usuário).
pub struct TokenCache {
    tokens: Mutex<HashMap<String, Token>>,
    /// Um login no navegador por vez.
    login: tokio::sync::Mutex<()>,
    opener: Mutex<Opener>,
}

impl Default for TokenCache {
    fn default() -> Self {
        Self {
            tokens: Mutex::default(),
            login: tokio::sync::Mutex::new(()),
            opener: Mutex::new(Arc::new(|u: &str| open_in_browser(u))),
        }
    }
}

impl TokenCache {
    pub fn clear(&self) {
        self.tokens.lock().unwrap().clear();
    }

    pub fn set_opener(&self, f: Opener) {
        *self.opener.lock().unwrap() = f;
    }

    fn valid(&self, key: &str) -> Option<String> {
        self.tokens
            .lock()
            .unwrap()
            .get(key)
            .filter(|t| t.expires > Instant::now())
            .map(|t| t.access.clone())
    }

    fn refresh_of(&self, key: &str) -> Option<String> {
        self.tokens
            .lock()
            .unwrap()
            .get(key)
            .and_then(|t| t.refresh.clone())
    }

    fn store(&self, key: String, t: TokenResponse) {
        // Renova um pouco antes de expirar.
        let margin = if t.ttl > Duration::from_secs(60) {
            Duration::from_secs(30)
        } else {
            Duration::ZERO
        };
        let old_refresh = self.refresh_of(&key);
        self.tokens.lock().unwrap().insert(
            key,
            Token {
                access: t.access,
                expires: Instant::now() + t.ttl.saturating_sub(margin),
                // O provedor pode não mandar outro refresh: fica o antigo.
                refresh: t.refresh.or(old_refresh),
            },
        );
    }
}

/// Abre a URL no navegador padrão. Erro só aparece no log: a tela mostra o link também.
pub fn open_in_browser(url: &str) {
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    if let Err(e) = r {
        eprintln!("não abri o navegador ({e}): {url}");
    }
}

/// Coloca a autenticação na requisição. Header que a requisição já tem
/// (`Authorization` escrito à mão, por exemplo) não é sobrescrito.
pub async fn apply(
    client: &reqwest::Client,
    cache: &TokenCache,
    auth: &Auth,
    req: &mut Request,
    vars: &HashMap<String, String>,
) -> Result<(), Error> {
    let r = |s: &str| resolve_vars(s, vars);
    match auth {
        Auth::Inherit | Auth::None => {}
        // Assinadas no envio (`http::send`), quando URL, headers e corpo estão prontos.
        Auth::AwsV4 { .. } | Auth::Digest { .. } | Auth::Oauth1 { .. } => {
            req.auth = Some(auth.clone());
        }
        Auth::Bearer { token } => set_header(req, "Authorization", format!("Bearer {}", r(token))),
        Auth::Basic { username, password } => {
            let pair = format!("{}:{}", r(username), r(password));
            set_header(
                req,
                "Authorization",
                format!("Basic {}", crate::http::base64(pair.as_bytes())),
            );
        }
        Auth::ApiKey {
            key,
            value,
            location,
        } => match location {
            ApiKeyIn::Header => set_header(req, &r(key), r(value)),
            ApiKeyIn::Query => {
                let pair = format!("{}={}", encode(&r(key)), encode(&r(value)));
                let (base, frag) = match req.url.split_once('#') {
                    Some((b, f)) => (b.to_string(), format!("#{f}")),
                    None => (req.url.clone(), String::new()),
                };
                let sep = if base.contains('?') { '&' } else { '?' };
                req.url = format!("{base}{sep}{pair}{frag}");
            }
        },
        Auth::Oauth2 {
            grant,
            token_url,
            client_id,
            client_secret,
            scope,
            username,
            password,
            auth_url,
            redirect_uri,
        } => {
            let o = OAuth {
                grant: *grant,
                token_url: r(token_url),
                client_id: r(client_id),
                client_secret: r(client_secret),
                scope: r(scope),
                username: r(username),
                password: r(password),
                auth_url: r(auth_url),
                redirect_uri: r(redirect_uri),
            };
            let token = token(client, cache, &o).await?;
            set_header(req, "Authorization", format!("Bearer {token}"));
        }
    }
    Ok(())
}

/// OAuth 2 com as variáveis já resolvidas.
struct OAuth {
    grant: OAuthGrant,
    token_url: String,
    client_id: String,
    client_secret: String,
    scope: String,
    username: String,
    password: String,
    auth_url: String,
    redirect_uri: String,
}

impl OAuth {
    fn key(&self) -> String {
        format!(
            "{:?}\n{}\n{}\n{}\n{}",
            self.grant, self.token_url, self.client_id, self.scope, self.username
        )
    }

    /// client_id e, se houver, client_secret.
    fn client_form(&self) -> Vec<(&'static str, String)> {
        let mut f = vec![("client_id", self.client_id.clone())];
        if !self.client_secret.is_empty() {
            f.push(("client_secret", self.client_secret.clone()));
        }
        f
    }
}

async fn token(client: &reqwest::Client, cache: &TokenCache, o: &OAuth) -> Result<String, Error> {
    let key = o.key();
    if let Some(t) = cache.valid(&key) {
        return Ok(t);
    }
    // Login no navegador: só um por vez (o segundo envio aproveita o token do primeiro).
    let _guard = if o.grant == OAuthGrant::AuthorizationCode {
        let g = cache.login.lock().await;
        if let Some(t) = cache.valid(&key) {
            return Ok(t);
        }
        Some(g)
    } else {
        None
    };
    // Expirou e tem refresh token: renova sem pedir login de novo.
    if let Some(refresh) = cache.refresh_of(&key) {
        let mut form = o.client_form();
        form.push(("grant_type", "refresh_token".into()));
        form.push(("refresh_token", refresh));
        if let Ok(t) = fetch_token(client, &o.token_url, &form).await {
            let access = t.access.clone();
            cache.store(key, t);
            return Ok(access);
        }
    }
    let mut form = o.client_form();
    match o.grant {
        OAuthGrant::ClientCredentials => form.push(("grant_type", "client_credentials".into())),
        OAuthGrant::Password => {
            form.push(("grant_type", "password".into()));
            form.push(("username", o.username.clone()));
            form.push(("password", o.password.clone()));
        }
        OAuthGrant::AuthorizationCode => {
            let opener = cache.opener.lock().unwrap().clone();
            let (code, verifier, redirect) = authorize(o, opener).await?;
            form.push(("grant_type", "authorization_code".into()));
            form.push(("code", code));
            form.push(("redirect_uri", redirect));
            form.push(("code_verifier", verifier));
        }
    }
    if !o.scope.is_empty() && o.grant != OAuthGrant::AuthorizationCode {
        form.push(("scope", o.scope.clone()));
    }
    let t = fetch_token(client, &o.token_url, &form).await?;
    let access = t.access.clone();
    cache.store(key, t);
    Ok(access)
}

fn random_url_safe(n: usize) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    let mut b = vec![0u8; n];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| A[*x as usize % A.len()] as char).collect()
}

fn base64url(bytes: &[u8]) -> String {
    crate::http::base64(bytes)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

/// PKCE S256: o desafio é o SHA-256 do verificador, em base64url.
pub fn pkce_challenge(verifier: &str) -> String {
    base64url(&Sha256::digest(verifier.as_bytes()))
}

/// Abre o login e espera o provedor voltar no redirect com o código.
/// Devolve (código, verificador PKCE, redirect usado).
async fn authorize(o: &OAuth, open: Opener) -> Result<(String, String, String), Error> {
    let fail = |m: String| Error::Other(format!("OAuth 2: {m}"));
    if o.auth_url.is_empty() {
        return Err(fail("falta a URL de autorização (auth_url)".into()));
    }
    let redirect = if o.redirect_uri.is_empty() {
        DEFAULT_REDIRECT.to_string()
    } else {
        o.redirect_uri.clone()
    };
    let ru = url::Url::parse(&redirect).map_err(|e| fail(format!("redirect_uri inválido: {e}")))?;
    let host = ru.host_str().unwrap_or("");
    if ru.scheme() != "http" || !matches!(host, "127.0.0.1" | "localhost" | "[::1]") {
        return Err(fail(format!(
            "o redirect_uri precisa ser http://127.0.0.1:<porta>/... (é o Raven que recebe o código): {redirect}"
        )));
    }
    let port = ru.port_or_known_default().unwrap_or(80);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| {
            fail(format!(
                "não consegui escutar a porta {port} do redirect: {e}"
            ))
        })?;
    let verifier = random_url_safe(64);
    let state = random_url_safe(24);
    let mut au =
        url::Url::parse(&o.auth_url).map_err(|e| fail(format!("auth_url inválida: {e}")))?;
    {
        let mut q = au.query_pairs_mut();
        q.append_pair("response_type", "code")
            .append_pair("client_id", &o.client_id)
            .append_pair("redirect_uri", &redirect)
            .append_pair("state", &state)
            .append_pair("code_challenge", &pkce_challenge(&verifier))
            .append_pair("code_challenge_method", "S256");
        if !o.scope.is_empty() {
            q.append_pair("scope", &o.scope);
        }
    }
    open(au.as_str());
    let code = tokio::time::timeout(LOGIN_TIMEOUT, wait_code(&listener, ru.path(), &state))
        .await
        .map_err(|_| fail("o login no navegador não terminou em 5 minutos".into()))??;
    Ok((code, verifier, redirect))
}

/// Atende o redirect: confere o state, pega o código e responde uma página simples.
async fn wait_code(
    listener: &tokio::net::TcpListener,
    path: &str,
    state: &str,
) -> Result<String, Error> {
    let fail = |m: String| Error::Other(format!("OAuth 2: {m}"));
    loop {
        let (mut sock, _) = listener
            .accept()
            .await
            .map_err(|e| fail(format!("redirect: {e}")))?;
        let mut buf = Vec::new();
        let mut chunk = [0u8; 2048];
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 16 * 1024 {
            match sock.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        }
        let head = String::from_utf8_lossy(&buf);
        let target = head
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .unwrap_or("/");
        let u = url::Url::parse(&format!("http://x{target}")).ok();
        let Some(u) = u.filter(|u| u.path() == path) else {
            // favicon e afins
            let _ = sock
                .write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await;
            continue;
        };
        let q: HashMap<String, String> = u.query_pairs().into_owned().collect();
        let (ok, result) = if let Some(err) = q.get("error") {
            let desc = q.get("error_description").cloned().unwrap_or_default();
            (
                false,
                Err(fail(
                    format!("o provedor recusou: {err} {desc}")
                        .trim()
                        .to_string(),
                )),
            )
        } else if q.get("state").map(String::as_str) != Some(state) {
            (
                false,
                Err(fail("state não confere (resposta de outro login?)".into())),
            )
        } else if let Some(code) = q.get("code") {
            (true, Ok(code.clone()))
        } else {
            (false, Err(fail("o redirect veio sem código".into())))
        };
        let page = format!(
            "<!DOCTYPE html><meta charset=utf-8><title>Raven</title><body style=\"font:16px system-ui;display:grid;place-items:center;height:90vh;margin:0\"><div style=\"text-align:center\"><h2>{}</h2><p>{}</p></div>",
            if ok {
                "Login feito"
            } else {
                "Login não deu certo"
            },
            if ok {
                "Pode fechar esta aba e voltar ao Raven."
            } else {
                "Volte ao Raven para ver o erro."
            }
        );
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
            page.len()
        );
        let _ = sock.write_all(resp.as_bytes()).await;
        let _ = sock.shutdown().await;
        return result;
    }
}

struct TokenResponse {
    access: String,
    ttl: Duration,
    refresh: Option<String>,
}

async fn fetch_token(
    client: &reqwest::Client,
    url: &str,
    form: &[(&str, String)],
) -> Result<TokenResponse, Error> {
    let fail = |m: String| Error::Other(format!("OAuth 2: {m}"));
    let res = client
        .post(url)
        .header("Accept", "application/json")
        .form(form)
        .send()
        .await
        .map_err(|e| fail(format!("não consegui pedir o token em {url}: {e}")))?;
    let status = res.status();
    let text = res.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(fail(format!(
            "{url} respondeu {status}: {}",
            text.chars().take(300).collect::<String>()
        )));
    }
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| fail(format!("{url} não devolveu JSON")))?;
    let access = v["access_token"]
        .as_str()
        .ok_or_else(|| fail("a resposta não tem access_token".into()))?
        .to_string();
    let ttl = v["expires_in"]
        .as_u64()
        .or_else(|| v["expires_in"].as_str().and_then(|s| s.parse().ok()))
        .unwrap_or(3600);
    Ok(TokenResponse {
        access,
        ttl: Duration::from_secs(ttl),
        refresh: v["refresh_token"].as_str().map(String::from),
    })
}

/// A mesma auth com as `{{variáveis}}` trocadas em todos os campos.
pub fn with_vars(auth: &Auth, vars: &HashMap<String, String>) -> Auth {
    fn walk(v: &mut serde_json::Value, vars: &HashMap<String, String>) {
        match v {
            serde_json::Value::String(s) => *s = resolve_vars(s, vars),
            serde_json::Value::Object(m) => m.values_mut().for_each(|x| walk(x, vars)),
            _ => {}
        }
    }
    let Ok(mut v) = serde_json::to_value(auth) else {
        return auth.clone();
    };
    walk(&mut v, vars);
    serde_json::from_value(v).unwrap_or_else(|_| auth.clone())
}

fn set_header(req: &mut Request, name: &str, value: String) {
    if name.is_empty() || req.headers.keys().any(|h| h.eq_ignore_ascii_case(name)) {
        return;
    }
    req.headers.insert(name.to_string(), value);
}

/// Percent-encoding para query string (RFC 3986, caracteres não reservados ficam).
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> HashMap<String, String> {
        [("tok", "abc"), ("user", "ana"), ("k", "minha chave")]
            .into_iter()
            .map(|(a, b)| (a.into(), b.into()))
            .collect()
    }

    async fn applied(auth: Auth, mut req: Request) -> Request {
        apply(
            &reqwest::Client::new(),
            &TokenCache::default(),
            &auth,
            &mut req,
            &vars(),
        )
        .await
        .unwrap();
        req
    }

    #[tokio::test]
    async fn bearer_basic_e_api_key() {
        let r = applied(
            Auth::Bearer {
                token: "{{tok}}".into(),
            },
            Request::default(),
        )
        .await;
        assert_eq!(r.headers["Authorization"], "Bearer abc");

        let r = applied(
            Auth::Basic {
                username: "{{user}}".into(),
                password: "s3nha".into(),
            },
            Request::default(),
        )
        .await;
        assert_eq!(
            r.headers["Authorization"],
            format!("Basic {}", crate::http::base64(b"ana:s3nha"))
        );

        let r = applied(
            Auth::ApiKey {
                key: "X-Api-Key".into(),
                value: "{{k}}".into(),
                location: ApiKeyIn::Header,
            },
            Request::default(),
        )
        .await;
        assert_eq!(r.headers["X-Api-Key"], "minha chave");

        let req = Request {
            url: "http://x/a?b=1#frag".into(),
            ..Default::default()
        };
        let r = applied(
            Auth::ApiKey {
                key: "api_key".into(),
                value: "{{k}}".into(),
                location: ApiKeyIn::Query,
            },
            req,
        )
        .await;
        assert_eq!(r.url, "http://x/a?b=1&api_key=minha%20chave#frag");
    }

    #[tokio::test]
    async fn nao_sobrescreve_header_escrito() {
        let mut req = Request::default();
        req.headers
            .insert("authorization".into(), "Bearer manual".into());
        let r = applied(Auth::Bearer { token: "x".into() }, req).await;
        assert_eq!(r.headers.len(), 1);
        assert_eq!(r.headers["authorization"], "Bearer manual");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn authorization_code_com_pkce_e_refresh() {
        use axum::extract::{Form, Query, State};
        use axum::response::{IntoResponse, Redirect};
        use axum::routing::{get, post};
        type Q = HashMap<String, String>;
        #[derive(Default)]
        struct Prov {
            challenge: Mutex<String>,
            logins: Mutex<u32>,
        }
        let prov = Arc::new(Prov::default());
        let app = axum::Router::new()
            .route(
                "/authorize",
                get(|State(p): State<Arc<Prov>>, Query(q): Query<Q>| async move {
                    if q.get("code_challenge_method").map(String::as_str) != Some("S256") {
                        return (axum::http::StatusCode::BAD_REQUEST, "sem pkce").into_response();
                    }
                    *p.challenge.lock().unwrap() = q["code_challenge"].clone();
                    *p.logins.lock().unwrap() += 1;
                    Redirect::to(&format!("{}?code=abc&state={}", q["redirect_uri"], q["state"]))
                        .into_response()
                }),
            )
            .route(
                "/token",
                post(|State(p): State<Arc<Prov>>, Form(f): Form<Q>| async move {
                    let bad = (axum::http::StatusCode::BAD_REQUEST, "{}").into_response();
                    match f.get("grant_type").map(String::as_str) {
                        Some("authorization_code")
                            if f["code"] == "abc"
                                && pkce_challenge(&f["code_verifier"]) == *p.challenge.lock().unwrap() =>
                        {
                            axum::Json(serde_json::json!({"access_token": "t1", "expires_in": 1, "refresh_token": "r1"}))
                                .into_response()
                        }
                        Some("refresh_token") if f["refresh_token"] == "r1" => {
                            axum::Json(serde_json::json!({"access_token": "t2", "expires_in": 3600})).into_response()
                        }
                        _ => bad,
                    }
                }),
            )
            .with_state(prov.clone());
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();

        let cache = TokenCache::default();
        let opened = Arc::new(Mutex::new(Vec::<String>::new()));
        let o2 = opened.clone();
        // O "navegador": segue o redirect até o Raven.
        cache.set_opener(Arc::new(move |u: &str| {
            o2.lock().unwrap().push(u.to_string());
            let u = u.to_string();
            tokio::spawn(async move {
                let _ = reqwest::get(u).await;
            });
        }));
        let auth = Auth::Oauth2 {
            grant: OAuthGrant::AuthorizationCode,
            token_url: format!("{base}/token"),
            client_id: "app".into(),
            client_secret: String::new(),
            scope: "ler escrever".into(),
            username: String::new(),
            password: String::new(),
            auth_url: format!("{base}/authorize"),
            redirect_uri: format!("http://127.0.0.1:{port}/volta"),
        };
        let client = reqwest::Client::new();
        let send = || async {
            let mut req = Request::default();
            apply(&client, &cache, &auth, &mut req, &HashMap::new())
                .await
                .unwrap();
            req.headers["Authorization"].clone()
        };
        assert_eq!(send().await, "Bearer t1");
        let url = opened.lock().unwrap()[0].clone();
        assert!(
            url.contains("scope=ler+escrever") && url.contains("client_id=app"),
            "{url}"
        );
        // Expirou: renova com o refresh token, sem abrir o navegador de novo.
        tokio::time::sleep(Duration::from_millis(1100)).await;
        assert_eq!(send().await, "Bearer t2");
        assert_eq!(*prov.logins.lock().unwrap(), 1);
        assert_eq!(opened.lock().unwrap().len(), 1);

        // Redirect fora do localhost não serve (o Raven precisa receber o código).
        let mut bad = auth.clone();
        if let Auth::Oauth2 { redirect_uri, .. } = &mut bad {
            *redirect_uri = "https://app.exemplo.com/callback".into();
        }
        cache.clear();
        let mut req = Request::default();
        let e = apply(&client, &cache, &bad, &mut req, &HashMap::new())
            .await
            .unwrap_err();
        assert!(e.to_string().contains("127.0.0.1"), "{e}");
        // RFC 7636, apêndice B.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn yaml_legivel() {
        let a: Auth =
            serde_yaml_ng::from_str("type: api_key\nkey: k\nvalue: v\nin: query\n").unwrap();
        assert_eq!(
            a,
            Auth::ApiKey {
                key: "k".into(),
                value: "v".into(),
                location: ApiKeyIn::Query
            }
        );
        let a: Auth =
            serde_yaml_ng::from_str("type: oauth2\ntoken_url: u\nclient_id: c\n").unwrap();
        assert!(matches!(
            a,
            Auth::Oauth2 {
                grant: OAuthGrant::ClientCredentials,
                ..
            }
        ));
    }
}
