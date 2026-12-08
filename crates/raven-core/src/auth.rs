//! Aplica a autenticação (`Auth`) na requisição, já com as variáveis resolvidas.
//! O token do OAuth 2 é pedido ao servidor e guardado até perto de expirar.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::{ApiKeyIn, Auth, Error, OAuthGrant, Request, resolve_vars};

/// Tokens OAuth 2 já obtidos, por (URL do token, client id, escopo, usuário).
#[derive(Default)]
pub struct TokenCache(Mutex<HashMap<String, (String, Instant)>>);

impl TokenCache {
    pub fn clear(&self) {
        self.0.lock().unwrap().clear();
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
        } => {
            let token_url = r(token_url);
            let client_id = r(client_id);
            let scope = r(scope);
            let username = r(username);
            let key = format!("{token_url}\n{client_id}\n{scope}\n{username}");
            let cached = cache
                .0
                .lock()
                .unwrap()
                .get(&key)
                .filter(|(_, exp)| *exp > Instant::now())
                .map(|(t, _)| t.clone());
            let token = match cached {
                Some(t) => t,
                None => {
                    let mut form = vec![("client_id", client_id.clone())];
                    match grant {
                        OAuthGrant::ClientCredentials => {
                            form.push(("grant_type", "client_credentials".into()))
                        }
                        OAuthGrant::Password => {
                            form.push(("grant_type", "password".into()));
                            form.push(("username", username.clone()));
                            form.push(("password", r(password)));
                        }
                    }
                    let secret = r(client_secret);
                    if !secret.is_empty() {
                        form.push(("client_secret", secret));
                    }
                    if !scope.is_empty() {
                        form.push(("scope", scope.clone()));
                    }
                    let (token, ttl) = fetch_token(client, &token_url, &form).await?;
                    // Renova um pouco antes de expirar.
                    let exp = Instant::now() + ttl.saturating_sub(Duration::from_secs(30));
                    cache.0.lock().unwrap().insert(key, (token.clone(), exp));
                    token
                }
            };
            set_header(req, "Authorization", format!("Bearer {token}"));
        }
    }
    Ok(())
}

async fn fetch_token(
    client: &reqwest::Client,
    url: &str,
    form: &[(&str, String)],
) -> Result<(String, Duration), Error> {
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
    let token = v["access_token"]
        .as_str()
        .ok_or_else(|| fail("a resposta não tem access_token".into()))?
        .to_string();
    let ttl = v["expires_in"]
        .as_u64()
        .or_else(|| v["expires_in"].as_str().and_then(|s| s.parse().ok()))
        .unwrap_or(3600);
    Ok((token, Duration::from_secs(ttl)))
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
