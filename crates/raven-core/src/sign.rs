//! Assinaturas que dependem da requisição final: AWS Signature V4, Digest
//! (RFC 7616 / 2617) e OAuth 1.0a (HMAC-SHA1). Sem crates de cripto além do
//! `sha2`/`sha1`: HMAC e MD5 estão aqui.

use sha1::Sha1;
use sha2::{Digest, Sha256};

// ---------- primitivas ----------

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

/// HMAC (RFC 2104) para funções de bloco de 64 bytes (SHA-1, SHA-256).
fn hmac(hash: fn(&[u8]) -> Vec<u8>, key: &[u8], msg: &[u8]) -> Vec<u8> {
    let mut k = if key.len() > 64 {
        hash(key)
    } else {
        key.to_vec()
    };
    k.resize(64, 0);
    let mut inner: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    inner.extend_from_slice(msg);
    let mut outer: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    outer.extend_from_slice(&hash(&inner));
    hash(&outer)
}

pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> Vec<u8> {
    hmac(|d| Sha256::digest(d).to_vec(), key, msg)
}

pub fn hmac_sha1(key: &[u8], msg: &[u8]) -> Vec<u8> {
    hmac(|d| Sha1::digest(d).to_vec(), key, msg)
}

/// MD5 (RFC 1321). Só para o Digest, que ainda o usa por padrão.
pub fn md5(data: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: Vec<u32> = (0..64)
        .map(|i| ((i as f64 + 1.0).sin().abs() * 4_294_967_296.0) as u32)
        .collect();
    let mut st: [u32; 4] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64).wrapping_mul(8)).to_le_bytes());
    for chunk in msg.chunks(64) {
        let m: Vec<u32> = chunk
            .chunks(4)
            .map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
            .collect();
        let [mut a, mut b, mut c, mut d] = st;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        st[0] = st[0].wrapping_add(a);
        st[1] = st[1].wrapping_add(b);
        st[2] = st[2].wrapping_add(c);
        st[3] = st[3].wrapping_add(d);
    }
    let mut out = [0u8; 16];
    for (i, w) in st.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    out
}

/// Percent-encoding da AWS e do OAuth 1 (RFC 3986: só os não reservados ficam).
pub fn encode(s: &str, keep_slash: bool) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b'/' if keep_slash => "/".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Tira o percent-encoding (sem tratar `+` como espaço).
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(v) = std::str::from_utf8(&b[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Pares da query (decodificados), na ordem da URL.
fn query_pairs(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (decode(k), decode(v))
        })
        .collect()
}

/// Host como vai no header `Host` (porta só se não for a padrão do esquema).
fn host_header(url: &url::Url) -> String {
    let host = url.host_str().unwrap_or("");
    match url.port() {
        Some(p) => format!("{host}:{p}"),
        None => host.to_string(),
    }
}

// ---------- AWS Signature V4 ----------

pub struct AwsCreds<'a> {
    pub access_key: &'a str,
    pub secret_key: &'a str,
    pub region: &'a str,
    pub service: &'a str,
    pub session_token: &'a str,
}

/// Headers a acrescentar para assinar a requisição com SigV4: `X-Amz-Date`,
/// `X-Amz-Security-Token` (com session token), `X-Amz-Content-Sha256` (no S3)
/// e `Authorization`. `headers` são os que a requisição já tem; entram na
/// assinatura `host`, `content-type` e os `x-amz-*`. `payload` = `None`
/// (corpo em stream, como multipart) assina como `UNSIGNED-PAYLOAD`.
/// `amz_date` no formato `20150830T123600Z`.
pub fn sigv4(
    method: &str,
    url: &url::Url,
    headers: &[(String, String)],
    payload: Option<&[u8]>,
    c: &AwsCreds,
    amz_date: &str,
) -> Vec<(String, String)> {
    let s3 = c.service == "s3";
    let payload_hash = match payload {
        Some(p) => sha256_hex(p),
        None => "UNSIGNED-PAYLOAD".into(),
    };
    let mut add: Vec<(String, String)> = vec![("X-Amz-Date".into(), amz_date.into())];
    if !c.session_token.is_empty() {
        add.push(("X-Amz-Security-Token".into(), c.session_token.into()));
    }
    let has = |n: &str| headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(n));
    if s3 && !has("x-amz-content-sha256") {
        add.push(("X-Amz-Content-Sha256".into(), payload_hash.clone()));
    }

    // Headers assinados: nome em minúsculas, valor sem espaços sobrando.
    let mut signed: Vec<(String, String)> = vec![("host".into(), host_header(url))];
    for (k, v) in headers.iter().chain(add.iter()) {
        let k = k.trim().to_ascii_lowercase();
        if k == "content-type" || k.starts_with("x-amz-") {
            let v = v.split_whitespace().collect::<Vec<_>>().join(" ");
            match signed.iter_mut().find(|(n, _)| *n == k) {
                Some(e) => e.1 = format!("{},{v}", e.1),
                None => signed.push((k, v)),
            }
        }
    }
    signed.sort();
    let canonical_headers: String = signed.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    let signed_names = signed
        .iter()
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>()
        .join(";");

    // URI: segmentos codificados uma vez no S3 e duas nos outros serviços.
    let path = if url.path().is_empty() {
        "/"
    } else {
        url.path()
    };
    let canonical_uri = path
        .split('/')
        .map(|seg| {
            let once = encode(&decode(seg), false);
            if s3 { once } else { encode(&once, false) }
        })
        .collect::<Vec<_>>()
        .join("/");
    let mut q: Vec<(String, String)> = query_pairs(url.query().unwrap_or(""))
        .into_iter()
        .map(|(k, v)| (encode(&k, false), encode(&v, false)))
        .collect();
    q.sort();
    let canonical_query = q
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");

    let canonical = format!(
        "{}\n{canonical_uri}\n{canonical_query}\n{canonical_headers}\n{signed_names}\n{payload_hash}",
        method.to_uppercase()
    );
    let date = &amz_date[..8.min(amz_date.len())];
    let scope = format!("{date}/{}/{}/aws4_request", c.region, c.service);
    let to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
        sha256_hex(canonical.as_bytes())
    );
    let mut key = hmac_sha256(format!("AWS4{}", c.secret_key).as_bytes(), date.as_bytes());
    for part in [c.region, c.service, "aws4_request"] {
        key = hmac_sha256(&key, part.as_bytes());
    }
    let signature = hex(&hmac_sha256(&key, to_sign.as_bytes()));
    add.push((
        "Authorization".into(),
        format!(
            "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_names}, Signature={signature}",
            c.access_key
        ),
    ));
    add
}

/// `20150830T123600Z` de agora (UTC).
pub fn amz_now() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    crate::vars::iso(now.as_secs(), 0, true)
        .chars()
        .filter(|c| *c != '-' && *c != ':')
        .take(15)
        .collect::<String>()
        + "Z"
}

// ---------- Digest ----------

/// Desafio `WWW-Authenticate: Digest ...` do servidor.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DigestChallenge {
    pub realm: String,
    pub nonce: String,
    pub opaque: Option<String>,
    /// `MD5`, `MD5-sess`, `SHA-256` ou `SHA-256-sess`.
    pub algorithm: String,
    /// Tem `auth` entre os qop oferecidos. Sem qop nenhum: modo antigo (RFC 2069).
    pub qop_auth: bool,
}

/// Lê os desafios Digest de um header `WWW-Authenticate` (pode vir junto com
/// outros esquemas). Algoritmos que não conhecemos ficam de fora.
pub fn parse_digest(header: &str) -> Vec<DigestChallenge> {
    let mut out = Vec::new();
    let mut rest = header;
    while let Some(i) = rest.to_ascii_lowercase().find("digest ") {
        rest = &rest[i + 7..];
        let (params, used) = auth_params(rest);
        rest = &rest[used..];
        let get = |k: &str| {
            params
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(k))
                .map(|(_, v)| v.clone())
        };
        let algorithm = get("algorithm").unwrap_or_else(|| "MD5".into());
        if !matches!(
            algorithm.to_ascii_uppercase().as_str(),
            "MD5" | "MD5-SESS" | "SHA-256" | "SHA-256-SESS"
        ) {
            continue;
        }
        let qop = get("qop");
        // Só auth-int: não sabemos fazer.
        if qop
            .as_ref()
            .is_some_and(|q| !q.split(',').any(|x| x.trim().eq_ignore_ascii_case("auth")))
        {
            continue;
        }
        out.push(DigestChallenge {
            realm: get("realm").unwrap_or_default(),
            nonce: get("nonce").unwrap_or_default(),
            opaque: get("opaque"),
            algorithm,
            qop_auth: qop.is_some(),
        });
    }
    // SHA-256 primeiro, como pede a RFC 7616.
    out.sort_by_key(|c| !c.algorithm.to_ascii_uppercase().starts_with("SHA-256"));
    out
}

/// `chave=valor, chave="valor"` até o próximo esquema (palavra sem `=`).
/// Devolve os pares e quantos bytes leu.
fn auth_params(s: &str) -> (Vec<(String, String)>, usize) {
    let b = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    loop {
        while i < b.len() && (b[i] == b',' || b[i].is_ascii_whitespace()) {
            i += 1;
        }
        let start = i;
        while i < b.len() && b[i] != b'=' && b[i] != b',' && !b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            return (out, start);
        }
        let key = s[start..i].to_string();
        i += 1;
        let mut val = String::new();
        if i < b.len() && b[i] == b'"' {
            i += 1;
            while i < b.len() && b[i] != b'"' {
                if b[i] == b'\\' && i + 1 < b.len() {
                    i += 1;
                }
                val.push(b[i] as char);
                i += 1;
            }
            i += 1;
        } else {
            let vs = i;
            while i < b.len() && b[i] != b',' && !b[i].is_ascii_whitespace() {
                i += 1;
            }
            val = s[vs..i].to_string();
        }
        out.push((key, val));
    }
}

/// Valor do header `Authorization: Digest ...` para responder ao desafio.
#[allow(clippy::too_many_arguments)]
pub fn digest_authorization(
    ch: &DigestChallenge,
    username: &str,
    password: &str,
    method: &str,
    uri: &str,
    cnonce: &str,
    nc: u32,
) -> String {
    let alg = ch.algorithm.to_ascii_uppercase();
    let h = |s: &str| -> String {
        if alg.starts_with("SHA-256") {
            sha256_hex(s.as_bytes())
        } else {
            hex(&md5(s.as_bytes()))
        }
    };
    let mut ha1 = h(&format!("{username}:{}:{password}", ch.realm));
    if alg.ends_with("-SESS") {
        ha1 = h(&format!("{ha1}:{}:{cnonce}", ch.nonce));
    }
    let ha2 = h(&format!("{}:{uri}", method.to_uppercase()));
    let nc = format!("{nc:08x}");
    let response = if ch.qop_auth {
        h(&format!("{ha1}:{}:{nc}:{cnonce}:auth:{ha2}", ch.nonce))
    } else {
        h(&format!("{ha1}:{}:{ha2}", ch.nonce))
    };
    let q = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let mut out = format!(
        "Digest username=\"{}\", realm=\"{}\", nonce=\"{}\", uri=\"{}\", algorithm={}, response=\"{response}\"",
        q(username),
        q(&ch.realm),
        q(&ch.nonce),
        q(uri),
        ch.algorithm
    );
    if ch.qop_auth {
        out.push_str(&format!(", qop=auth, nc={nc}, cnonce=\"{cnonce}\""));
    }
    if let Some(o) = &ch.opaque {
        out.push_str(&format!(", opaque=\"{}\"", q(o)));
    }
    out
}

/// Nonce aleatório em hex.
pub fn random_hex(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    let _ = getrandom::fill(&mut b);
    hex(&b)
}

// ---------- OAuth 1.0a ----------

pub struct OAuth1<'a> {
    pub consumer_key: &'a str,
    pub consumer_secret: &'a str,
    pub token: &'a str,
    pub token_secret: &'a str,
    pub realm: &'a str,
}

/// Header `Authorization: OAuth ...` assinado com HMAC-SHA1 (RFC 5849).
/// `form` são os campos de um corpo `x-www-form-urlencoded` (entram na assinatura).
pub fn oauth1_authorization(
    method: &str,
    url: &url::Url,
    form: &[(String, String)],
    o: &OAuth1,
    timestamp: u64,
    nonce: &str,
) -> String {
    let mut oauth: Vec<(String, String)> = vec![
        ("oauth_consumer_key".into(), o.consumer_key.into()),
        ("oauth_nonce".into(), nonce.into()),
        ("oauth_signature_method".into(), "HMAC-SHA1".into()),
        ("oauth_timestamp".into(), timestamp.to_string()),
    ];
    if !o.token.is_empty() {
        oauth.push(("oauth_token".into(), o.token.into()));
    }
    oauth.push(("oauth_version".into(), "1.0".into()));

    let mut params: Vec<(String, String)> = query_pairs(url.query().unwrap_or(""))
        .into_iter()
        .chain(form.iter().cloned())
        .chain(oauth.iter().cloned())
        .map(|(k, v)| (encode(&k, false), encode(&v, false)))
        .collect();
    params.sort();
    let param_str = params
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");
    let mut base_url = url.clone();
    base_url.set_query(None);
    base_url.set_fragment(None);
    let base = format!(
        "{}&{}&{}",
        method.to_uppercase(),
        encode(base_url.as_str(), false),
        encode(&param_str, false)
    );
    let key = format!(
        "{}&{}",
        encode(o.consumer_secret, false),
        encode(o.token_secret, false)
    );
    let sig = crate::http::base64(&hmac_sha1(key.as_bytes(), base.as_bytes()));
    oauth.push(("oauth_signature".into(), sig));
    let mut fields = Vec::new();
    if !o.realm.is_empty() {
        fields.push(format!("realm=\"{}\"", o.realm.replace('"', "")));
    }
    fields.extend(
        oauth
            .iter()
            .map(|(k, v)| format!("{k}=\"{}\"", encode(v, false))),
    );
    format!("OAuth {}", fields.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AKID: &str = "AKIDEXAMPLE";
    const SECRET: &str = "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY";

    fn creds(service: &str) -> AwsCreds<'_> {
        AwsCreds {
            access_key: AKID,
            secret_key: SECRET,
            region: "us-east-1",
            service,
            session_token: "",
        }
    }

    fn auth_of(h: &[(String, String)]) -> &str {
        &h.iter().find(|(k, _)| k == "Authorization").unwrap().1
    }

    #[test]
    fn primitivas() {
        assert_eq!(hex(&md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(
            hex(&md5(b"The quick brown fox jumps over the lazy dog")),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
        // RFC 4231, caso 2.
        assert_eq!(
            hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // RFC 2202, caso 2.
        assert_eq!(
            hex(&hmac_sha1(b"Jefe", b"what do ya want for nothing?")),
            "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79"
        );
    }

    /// aws-sig-v4-test-suite: get-vanilla e get-vanilla-query-order-key-case.
    #[test]
    fn sigv4_suite_oficial() {
        let url = url::Url::parse("https://example.amazonaws.com/").unwrap();
        let h = sigv4(
            "GET",
            &url,
            &[],
            Some(b""),
            &creds("service"),
            "20150830T123600Z",
        );
        assert_eq!(
            auth_of(&h),
            "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, SignedHeaders=host;x-amz-date, Signature=5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31"
        );
        assert!(h.contains(&("X-Amz-Date".into(), "20150830T123600Z".into())));

        let url =
            url::Url::parse("https://example.amazonaws.com/?Param2=value2&Param1=value1").unwrap();
        let h = sigv4(
            "GET",
            &url,
            &[],
            Some(b""),
            &creds("service"),
            "20150830T123600Z",
        );
        assert!(
            auth_of(&h).ends_with(
                "Signature=b97d918cfa904a5beff61c982a1b6f458b799221646efd99d3219ec94cdf2500"
            ),
            "{}",
            auth_of(&h)
        );
    }

    #[test]
    fn sigv4_s3_e_session_token() {
        let url = url::Url::parse("https://bucket.s3.amazonaws.com/a b.txt").unwrap();
        let mut c = creds("s3");
        c.session_token = "TOKEN";
        let h = sigv4(
            "PUT",
            &url,
            &[("Content-Type".into(), "text/plain".into())],
            Some(b"oi"),
            &c,
            "20150830T123600Z",
        );
        let names: Vec<&str> = h.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            names,
            [
                "X-Amz-Date",
                "X-Amz-Security-Token",
                "X-Amz-Content-Sha256",
                "Authorization"
            ]
        );
        assert_eq!(h[2].1, sha256_hex(b"oi"));
        assert!(auth_of(&h).contains(
            "SignedHeaders=content-type;host;x-amz-content-sha256;x-amz-date;x-amz-security-token,"
        ));
        assert_eq!(amz_now().len(), 16);
    }

    #[test]
    fn digest_rfc() {
        // RFC 2617, seção 3.5.
        let ch = DigestChallenge {
            realm: "testrealm@host.com".into(),
            nonce: "dcd98b7102dd2f0e8b11d0f600bfb0c093".into(),
            opaque: Some("5ccc069c403ebaf9f0171e9517f40e41".into()),
            algorithm: "MD5".into(),
            qop_auth: true,
        };
        let a = digest_authorization(
            &ch,
            "Mufasa",
            "Circle Of Life",
            "GET",
            "/dir/index.html",
            "0a4f113b",
            1,
        );
        assert!(
            a.contains("response=\"6629fae49393a05397450978507c4ef1\""),
            "{a}"
        );
        assert!(a.contains("nc=00000001") && a.contains("opaque=\"5ccc069c"));

        // RFC 7616, seção 3.9.1.
        let mut ch = DigestChallenge {
            realm: "http-auth@example.org".into(),
            nonce: "7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v".into(),
            opaque: Some("FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS".into()),
            algorithm: "SHA-256".into(),
            qop_auth: true,
        };
        let cnonce = "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ";
        let a = digest_authorization(
            &ch,
            "Mufasa",
            "Circle of Life",
            "GET",
            "/dir/index.html",
            cnonce,
            1,
        );
        assert!(
            a.contains(
                "response=\"753927fa0e85d155564e2e272a28d1802ca10daf4496794697cf8db5856cb6c1\""
            ),
            "{a}"
        );
        ch.algorithm = "MD5".into();
        let a = digest_authorization(
            &ch,
            "Mufasa",
            "Circle of Life",
            "GET",
            "/dir/index.html",
            cnonce,
            1,
        );
        assert!(
            a.contains("response=\"8ca523f5e9506fed4657c9700eebdbec\""),
            "{a}"
        );
    }

    #[test]
    fn le_desafios() {
        let h = r#"Basic realm="x", Digest realm="http-auth@example.org", qop="auth, auth-int", algorithm=MD5, nonce="abc", opaque="op", Digest realm="http-auth@example.org", qop="auth", algorithm=SHA-256, nonce="def""#;
        let c = parse_digest(h);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].algorithm, "SHA-256");
        assert_eq!(c[0].nonce, "def");
        assert_eq!(c[1].opaque.as_deref(), Some("op"));
        assert!(c[1].qop_auth);
        assert!(parse_digest(r#"Digest realm="r", qop="auth-int", nonce="n""#).is_empty());
        assert!(!parse_digest(r#"Digest realm="r", nonce="n""#)[0].qop_auth);
    }

    /// Exemplo da documentação do Twitter (o clássico de OAuth 1.0a).
    #[test]
    fn oauth1_hmac_sha1() {
        let url = url::Url::parse(
            "https://api.twitter.com/1.1/statuses/update.json?include_entities=true",
        )
        .unwrap();
        let form = vec![(
            "status".to_string(),
            "Hello Ladies + Gentlemen, a signed OAuth request!".to_string(),
        )];
        let o = OAuth1 {
            consumer_key: "xvz1evFS4wEEPTGEFPHBog",
            consumer_secret: "kAcSOqF21Fu85e7zjz7ZN2U4ZRhfV3WpwPAoE3Z7kBw",
            token: "370773112-GmHxMAgYyLbNEtIKZeRNFsMKPR9EyMZeS9weJAEb",
            token_secret: "LswwdoUaIvS8ltyTt5jkRh4J50vUPVVHtR2YPi5kE",
            realm: "",
        };
        let a = oauth1_authorization(
            "POST",
            &url,
            &form,
            &o,
            1318622958,
            "kYjzVBB8Y0ZFabxSWbWovY3uYSQ2pTgmZeNu2VS4cg",
        );
        assert!(
            a.contains("oauth_signature=\"hCtSmYh%2BiHYCEqBWrE7C7hYmtUk%3D\""),
            "{a}"
        );
    }
}
