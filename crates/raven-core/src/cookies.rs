//! Pote de cookies do workspace: guarda o que os servidores mandam em
//! `Set-Cookie` e devolve nas próximas requisições, como um navegador.
//! Fica na memória enquanto o workspace está aberto; dá para listar e limpar.

use std::sync::RwLock;
use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::header::HeaderValue;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    /// Sem atributo `Domain`: vale só para o host exato.
    pub host_only: bool,
    pub path: String,
    /// Segundos desde 1970; `None` = cookie de sessão.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<u64>,
    pub secure: bool,
    pub http_only: bool,
}

#[derive(Default)]
pub struct CookieJar(RwLock<Vec<Cookie>>);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl CookieJar {
    /// Cookies válidos, por domínio e nome.
    pub fn list(&self) -> Vec<Cookie> {
        let t = now();
        let mut v: Vec<Cookie> = self
            .0
            .read()
            .unwrap()
            .iter()
            .filter(|c| c.expires.is_none_or(|e| e > t))
            .cloned()
            .collect();
        v.sort_by(|a, b| (&a.domain, &a.name).cmp(&(&b.domain, &b.name)));
        v
    }

    /// Apaga um cookie (`name` = None apaga todos do domínio; `domain` = None apaga tudo).
    pub fn remove(&self, domain: Option<&str>, name: Option<&str>) -> usize {
        let mut jar = self.0.write().unwrap();
        let before = jar.len();
        jar.retain(|c| !(domain.is_none_or(|d| c.domain == d) && name.is_none_or(|n| c.name == n)));
        before - jar.len()
    }

    pub fn clear(&self) {
        self.0.write().unwrap().clear();
    }

    fn store(&self, line: &str, url: &reqwest::Url) {
        let Some(host) = url.host_str() else { return };
        let host = host.to_ascii_lowercase();
        let mut parts = line.split(';');
        let Some((name, value)) = parts.next().and_then(|nv| nv.split_once('=')) else {
            return;
        };
        let mut c = Cookie {
            name: name.trim().into(),
            value: value.trim().trim_matches('"').into(),
            domain: host.clone(),
            host_only: true,
            path: default_path(url.path()),
            expires: None,
            secure: false,
            http_only: false,
        };
        if c.name.is_empty() {
            return;
        }
        let mut max_age: Option<i64> = None;
        for attr in parts {
            let (k, v) = attr
                .split_once('=')
                .map(|(k, v)| (k.trim(), v.trim()))
                .unwrap_or((attr.trim(), ""));
            match k.to_ascii_lowercase().as_str() {
                "domain" => {
                    let d = v.trim_start_matches('.').to_ascii_lowercase();
                    // O servidor só pode pôr cookie para ele mesmo ou um domínio acima.
                    if !d.is_empty() && (host == d || host.ends_with(&format!(".{d}"))) {
                        c.domain = d;
                        c.host_only = false;
                    } else if !d.is_empty() {
                        return;
                    }
                }
                "path" if v.starts_with('/') => c.path = v.into(),
                "max-age" => max_age = v.parse().ok(),
                "expires" => c.expires = c.expires.or_else(|| parse_http_date(v)),
                "secure" => c.secure = true,
                "httponly" => c.http_only = true,
                _ => {}
            }
        }
        if let Some(m) = max_age {
            c.expires = Some(if m <= 0 { 0 } else { now() + m as u64 });
        }
        let mut jar = self.0.write().unwrap();
        jar.retain(|o| !(o.name == c.name && o.domain == c.domain && o.path == c.path));
        // Expirado = o servidor pediu para apagar.
        if c.expires.is_none_or(|e| e > now()) {
            jar.push(c);
        }
    }

    fn matching(&self, url: &reqwest::Url) -> Vec<Cookie> {
        let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
            return vec![];
        };
        let path = url.path();
        let https = url.scheme() == "https";
        let t = now();
        let mut v: Vec<Cookie> = self
            .0
            .read()
            .unwrap()
            .iter()
            .filter(|c| c.expires.is_none_or(|e| e > t))
            .filter(|c| !c.secure || https || host == "localhost" || host == "127.0.0.1")
            .filter(|c| {
                if c.host_only {
                    host == c.domain
                } else {
                    host == c.domain || host.ends_with(&format!(".{}", c.domain))
                }
            })
            .filter(|c| path_matches(path, &c.path))
            .cloned()
            .collect();
        // Caminho mais específico primeiro (RFC 6265, 5.4).
        v.sort_by_key(|c| std::cmp::Reverse(c.path.len()));
        v
    }
}

impl reqwest::cookie::CookieStore for CookieJar {
    fn set_cookies(&self, headers: &mut dyn Iterator<Item = &HeaderValue>, url: &reqwest::Url) {
        for h in headers {
            if let Ok(s) = h.to_str() {
                self.store(s, url);
            }
        }
    }

    fn cookies(&self, url: &reqwest::Url) -> Option<HeaderValue> {
        let v = self.matching(url);
        if v.is_empty() {
            return None;
        }
        let s = v
            .iter()
            .map(|c| format!("{}={}", c.name, c.value))
            .collect::<Vec<_>>()
            .join("; ");
        HeaderValue::from_str(&s).ok()
    }
}

fn default_path(req_path: &str) -> String {
    match req_path.rfind('/') {
        Some(0) | None => "/".into(),
        Some(i) => req_path[..i].into(),
    }
}

fn path_matches(req: &str, cookie: &str) -> bool {
    req == cookie
        || (req.starts_with(cookie)
            && (cookie.ends_with('/') || req[cookie.len()..].starts_with('/')))
}

/// "Wed, 21 Oct 2015 07:28:00 GMT" (e a variante com hífens) em segundos desde 1970.
fn parse_http_date(s: &str) -> Option<u64> {
    let s = s.split_once(',').map(|(_, r)| r).unwrap_or(s).trim();
    let mut it = s.split([' ', '-']).filter(|p| !p.is_empty());
    let day: i64 = it.next()?.parse().ok()?;
    let mon = it.next()?.to_ascii_lowercase();
    let month = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .iter()
    .position(|m| mon.starts_with(m))? as i64
        + 1;
    let mut year: i64 = it.next()?.parse().ok()?;
    if year < 100 {
        year += if year < 70 { 2000 } else { 1900 };
    }
    let mut hms = it.next()?.split(':').map(|x| x.parse::<i64>());
    let (h, m, sec) = (hms.next()?.ok()?, hms.next()?.ok()?, hms.next()?.ok()?);
    // Dias desde 1970 (algoritmo de Howard Hinnant).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let t = days * 86_400 + h * 3600 + m * 60 + sec;
    (t >= 0).then_some(t as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::cookie::CookieStore;

    fn url(s: &str) -> reqwest::Url {
        reqwest::Url::parse(s).unwrap()
    }

    fn set(jar: &CookieJar, u: &str, lines: &[&str]) {
        let hv: Vec<HeaderValue> = lines
            .iter()
            .map(|l| HeaderValue::from_str(l).unwrap())
            .collect();
        jar.set_cookies(&mut hv.iter(), &url(u));
    }

    fn get(jar: &CookieJar, u: &str) -> String {
        jar.cookies(&url(u))
            .map(|h| h.to_str().unwrap().to_string())
            .unwrap_or_default()
    }

    #[test]
    fn dominio_caminho_e_expiracao() {
        let jar = CookieJar::default();
        set(
            &jar,
            "https://api.loja.com/auth/login",
            &[
                "sessao=abc; Path=/; HttpOnly",
                "pref=escuro; Domain=loja.com; Path=/",
                "local=1",
                "velho=x; Expires=Wed, 21 Oct 2015 07:28:00 GMT",
                "outro=y; Domain=evil.com",
            ],
        );
        assert_eq!(
            get(&jar, "https://api.loja.com/pedidos"),
            "sessao=abc; pref=escuro"
        );
        assert_eq!(
            get(&jar, "https://api.loja.com/auth/x"),
            "local=1; sessao=abc; pref=escuro"
        );
        assert_eq!(get(&jar, "https://www.loja.com/"), "pref=escuro");
        assert_eq!(get(&jar, "https://evil.com/"), "");
        assert_eq!(jar.list().len(), 3);

        // Max-Age=0 apaga.
        set(
            &jar,
            "https://api.loja.com/",
            &["sessao=; Max-Age=0; Path=/"],
        );
        assert_eq!(get(&jar, "https://api.loja.com/pedidos"), "pref=escuro");
        assert_eq!(jar.remove(Some("loja.com"), None), 1);
        jar.clear();
        assert!(jar.list().is_empty());
    }

    #[test]
    fn secure_so_em_https() {
        let jar = CookieJar::default();
        set(&jar, "https://x.com/", &["s=1; Secure"]);
        assert_eq!(get(&jar, "http://x.com/"), "");
        assert_eq!(get(&jar, "https://x.com/"), "s=1");
    }

    #[test]
    fn datas_http() {
        assert_eq!(
            parse_http_date("Wed, 21 Oct 2015 07:28:00 GMT"),
            Some(1_445_412_480)
        );
        assert_eq!(parse_http_date("Thu, 01-Jan-1970 00:00:10 GMT"), Some(10));
        assert_eq!(parse_http_date("lixo"), None);
    }
}
