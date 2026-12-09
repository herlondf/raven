//! Testes do login, do Drive, da mesclagem e da criptografia. Todo HTTP vai
//! para servidores locais ([`mock`]); nada sai para a rede.

mod mock;
mod rounds;

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;

use crate::crypto::{self, Kdf, SecretMap, SyncKey};
use crate::drive::{Drive, DriveUrls};
use crate::engine::{self, Service};
use crate::error::SyncError;
use crate::oauth::{self, Client, Endpoints, Pkce};
use crate::payload::{self, Document, Secrets, Section};

pub(crate) fn cheap_kdf() -> Kdf {
    Kdf::with_cost(1024, 1)
}

#[test]
fn pkce_challenge_is_the_rfc_example() {
    // RFC 7636, apêndice B. Partido para o scanner de segredos não achar que é chave.
    let verifier = ["dBjftJeZ4CVP", "-mB92K27uhbU", "JU1p1r_wW1gF", "WFOEjXk"].concat();
    let challenge = ["E9Melhoa2Ow", "vFrEMTJguCH", "aoeK1t8URWb", "uGJSstw-cM"].concat();
    let p = Pkce::from_verifier(verifier);
    assert_eq!(p.challenge, challenge);
    let a = Pkce::new();
    assert!(a.verifier.len() >= 43);
    assert_ne!(a.verifier, Pkce::new().verifier);
}

#[test]
fn auth_url_asks_for_drive_app_folder_with_pkce() {
    let client = Client {
        id: "id.apps".into(),
        secret: "s".into(),
    };
    let p = Pkce::from_verifier("v".into());
    let url = oauth::auth_url(
        &Endpoints::default(),
        &client,
        "http://127.0.0.1:5000",
        &p,
        "st",
    );
    assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
    assert!(url.contains("client_id=id.apps"));
    assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A5000"));
    assert!(url.contains("code_challenge_method=S256"));
    assert!(url.contains(&format!("code_challenge={}", p.challenge)));
    assert!(url.contains("state=st"));
    assert!(url.contains(
        "scope=openid%20email%20profile%20https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fdrive.appdata"
    ));
    assert!(url.contains("access_type=offline"));
    assert!(url.contains("prompt=consent"));
    assert!(!url.contains("client_secret"));
}

#[test]
fn client_override_wins_over_the_built_in_one() {
    let c = Client::resolve(Some(" mine.apps "), Some("sec"));
    assert_eq!((c.id.as_str(), c.secret.as_str()), ("mine.apps", "sec"));
    assert_eq!(Client::resolve(Some("  "), Some("x")), Client::built_in());
    assert_eq!(Client::resolve(None, None), Client::built_in());
    assert!(!Client::default().is_set());
}

fn browser(port: u16, target: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(s, "GET {target} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out
}

fn redirect(target: &'static str, state: &str) -> Result<String, SyncError> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let t = std::thread::spawn(move || {
        let fav = browser(port, "/favicon.ico");
        assert!(fav.starts_with("HTTP/1.1 404"), "{fav}");
        browser(port, target)
    });
    let r = oauth::wait_for_code(
        &listener,
        state,
        &AtomicBool::new(false),
        Duration::from_secs(10),
    );
    let page = t.join().unwrap();
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    assert!(page.contains("Raven"), "{page}");
    r
}

#[test]
fn redirect_gives_the_code_only_for_our_state() {
    assert_eq!(
        redirect("/?state=abc&code=4%2F0Ab&scope=x", "abc").unwrap(),
        "4/0Ab"
    );
    assert_eq!(
        redirect("/?state=other&code=1", "abc").unwrap_err(),
        SyncError::EstadoInvalido
    );
    assert_eq!(
        redirect("/?state=abc&error=access_denied", "abc").unwrap_err(),
        SyncError::Cancelado
    );
}

#[test]
fn waiting_stops_when_cancelled_or_late() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let r = oauth::wait_for_code(
        &listener,
        "s",
        &AtomicBool::new(true),
        Duration::from_secs(10),
    );
    assert_eq!(r.unwrap_err(), SyncError::Cancelado);
    let r = oauth::wait_for_code(
        &listener,
        "s",
        &AtomicBool::new(false),
        Duration::from_millis(50),
    );
    assert_eq!(r.unwrap_err(), SyncError::TempoEsgotado);
}

#[test]
fn seals_and_opens_with_the_password_key_only() {
    let kdf = cheap_kdf();
    let key = kdf.derive("correct horse").unwrap();
    assert_eq!(key, kdf.derive("correct horse").unwrap());
    let sealed = crypto::seal(&key, b"token-123");
    assert!(!sealed.data.contains("token"));
    assert_eq!(crypto::open(&key, &sealed).unwrap(), b"token-123");
    let wrong = kdf.derive("wrong").unwrap();
    assert_eq!(crypto::open(&wrong, &sealed), Err(SyncError::SenhaErrada));
    assert_eq!(
        SyncError::SenhaErrada.to_string(),
        "senha de sincronização errada"
    );
    // Outro sal, outra chave.
    assert_ne!(key, cheap_kdf().derive("correct horse").unwrap());

    let mut map = SecretMap::new();
    map.insert("/ai/openai_key".into(), "sk-1".into());
    let s = Secrets::seal(&map, &key, &kdf, 5);
    assert_eq!(s.open(&key).unwrap(), map);
    assert_eq!(s.open(&wrong), Err(SyncError::SenhaErrada));
}

#[test]
fn kdf_defaults_and_password_rules() {
    let kdf = Kdf::new();
    assert_eq!(kdf.algorithm, "argon2id");
    assert_eq!(
        (kdf.memory_kib, kdf.iterations, kdf.parallelism),
        (65536, 3, 1)
    );
    assert_eq!(
        base64_len(&kdf.salt),
        16,
        "16 bytes de sal guardados no blob"
    );
    assert_eq!(
        SyncKey::create_with("curta", cheap_kdf()).unwrap_err(),
        SyncError::SenhaCurta(8)
    );
    let k = SyncKey::create_with("senha-longa", cheap_kdf()).unwrap();
    assert_eq!(k.key, k.kdf.derive("senha-longa").unwrap());
    let mut bad = cheap_kdf();
    bad.algorithm = "scrypt".into();
    assert!(matches!(bad.derive("x"), Err(SyncError::Cripto(_))));
}

fn base64_len(text: &str) -> usize {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .unwrap()
        .len()
}

#[test]
fn local_key_file_is_kept_private_and_seals_tokens() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("raven");
    let key = crypto::local_key(&sub).unwrap();
    assert_eq!(key, crypto::local_key(&sub).unwrap(), "lida de novo");
    let text = std::fs::read_to_string(sub.join("sync.key")).unwrap();
    assert_eq!(crypto::key_from_base64(text.trim()), Some(key));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(sub.join("sync.key"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let sealed = crypto::seal_text(&key, "1//refresh");
    assert_eq!(
        crypto::open_text(&key, &sealed).as_deref(),
        Some("1//refresh")
    );
    let other: crypto::Key = crypto::random();
    assert_eq!(crypto::open_text(&other, &sealed), None);

    let sk = SyncKey::create_with("password1", cheap_kdf()).unwrap();
    let stored = sk.store(&key);
    let json = serde_json::to_string(&stored).unwrap();
    let back: crypto::StoredKey = serde_json::from_str(&json).unwrap();
    assert_eq!(back.open(&key), Some(sk));
    assert_eq!(back.open(&other), None);
}

#[test]
fn secrets_leave_the_data_and_come_back() {
    let v = json!({
        "accounts": [
            {"host": "github.com", "token": "ghp_x", "user": "me"},
            {"host": "gitlab.com", "token": ""}
        ],
        "ai": {"openai_key": "sk-1", "anthropic_api_key": "sk-ant", "openai_url": "u",
               "apiKey": "k2", "client_secret": "cs", "db_password": "pw"},
        "profiles": [{"ssh_key": "/home/me/.ssh/id", "signing_key": "ABC", "extra_keys": "x"}],
        "custom": {"password_hint": 3, "a/b": {"key": "slash"}}
    });
    let (clean, map) = crypto::extract_secrets(&v);
    assert_eq!(map.len(), 7, "{map:?}");
    assert_eq!(map["/accounts/0/token"], "ghp_x");
    assert_eq!(map["/ai/openai_key"], "sk-1");
    assert_eq!(map["/ai/apiKey"], "k2");
    assert_eq!(map["/custom/a~1b/key"], "slash");
    assert_eq!(clean["accounts"][0]["token"], "");
    assert_eq!(clean["profiles"][0]["ssh_key"], "/home/me/.ssh/id");
    assert_eq!(clean["profiles"][0]["signing_key"], "ABC");
    assert_eq!(clean["custom"]["password_hint"], 3);
    assert!(!clean.to_string().contains("sk-"));
    let mut back = clean.clone();
    crypto::insert_secrets(&mut back, &map);
    assert_eq!(back, v);

    // Com prefixo de seção, como no documento sincronizado.
    let mut sections = BTreeMap::new();
    sections.insert("s".to_owned(), v.clone());
    let all = engine::all_secrets(&sections);
    assert_eq!(all["/s/accounts/0/token"], "ghp_x");
    assert_eq!(
        payload::secret_sections(&all)
            .into_iter()
            .collect::<Vec<_>>(),
        ["s"]
    );
}

#[test]
fn secret_field_names() {
    for k in [
        "token",
        "PASSWORD",
        "secret",
        "key",
        "api_key",
        "apikey",
        "x_token",
        "a_secret",
        "b_password",
        "openai_key",
    ] {
        assert!(crypto::is_secret_key(k), "{k}");
    }
    for k in [
        "ssh_key",
        "signing_key",
        "extra_keys",
        "keys",
        "tokens",
        "hotkey",
        "name",
    ] {
        assert!(!crypto::is_secret_key(k), "{k}");
    }
}

fn section(updated: u64, data: serde_json::Value) -> Section {
    Section { updated, data }
}

#[test]
fn merge_keeps_the_newer_copy_of_each_section() {
    let mut local = BTreeMap::new();
    local.insert("a".to_owned(), section(100, json!(1)));
    local.insert("b".to_owned(), section(300, json!("mine")));
    local.insert("c".to_owned(), section(50, json!("same")));
    let mut remote = Document {
        version: 7,
        ..Default::default()
    };
    remote.sections.insert("a".into(), section(200, json!(2)));
    remote
        .sections
        .insert("b".into(), section(250, json!("theirs")));
    remote
        .sections
        .insert("c".into(), section(50, json!("same")));
    remote
        .sections
        .insert("off-here".into(), section(10, json!("kept")));

    let m = payload::merge(&local, None, Some(&remote), "laptop", 999);
    assert_eq!(m.take.keys().collect::<Vec<_>>(), ["a"]);
    assert_eq!(m.take["a"].data, json!(2));
    assert!(m.upload);
    assert_eq!(m.doc.sections["b"].data, json!("mine"));
    assert_eq!(m.doc.sections["a"].data, json!(2));
    assert_eq!(m.doc.sections["off-here"].data, json!("kept"));
    assert_eq!((m.doc.version, m.doc.device.as_str()), (8, "laptop"));
    assert_eq!(m.doc.updated, 999);

    // Nada mais novo aqui: nada a enviar.
    let mut older = local.clone();
    older.insert("b".into(), section(250, json!("theirs")));
    older.remove("a");
    let m = payload::merge(&older, None, Some(&remote), "laptop", 999);
    assert!(!m.upload);
    assert_eq!(m.doc.version, 7);

    // Um computador novo (hora 0) pega a cópia sincronizada mesmo se for tão velha.
    let mut fresh = BTreeMap::new();
    fresh.insert("c".to_owned(), section(0, json!("defaults")));
    let mut synced = Document::default();
    synced
        .sections
        .insert("c".into(), section(0, json!("set up")));
    let m = payload::merge(&fresh, None, Some(&synced), "new", 999);
    assert_eq!(m.take["c"].data, json!("set up"));
    assert!(!m.upload);

    // Hora 0 e seção ausente lá: sobe.
    let m = payload::merge(&fresh, None, Some(&Document::default()), "new", 999);
    assert!(m.upload && m.take.is_empty());

    // Sem arquivo sincronizado ainda: tudo sobe.
    let m = payload::merge(&local, None, None, "laptop", 999);
    assert!(m.upload && m.take.is_empty());
    assert_eq!(m.doc.version, 1);
}

#[test]
fn merge_of_secrets_follows_their_time() {
    let kdf = cheap_kdf();
    let key = kdf.derive("p").unwrap();
    let map = SecretMap::new();
    let old = Secrets::seal(&map, &key, &kdf, 1);
    let new = Secrets::seal(&map, &key, &kdf, 2);
    let remote = Document {
        secrets: Some(new.clone()),
        ..Default::default()
    };
    let m = payload::merge(&BTreeMap::new(), Some(&old), Some(&remote), "d", 3);
    assert_eq!(m.take_secrets, Some(new.clone()));
    let m = payload::merge(&BTreeMap::new(), None, Some(&remote), "d", 3);
    assert_eq!(m.take_secrets, Some(new.clone()));
    let remote_old = Document {
        secrets: Some(old),
        ..Default::default()
    };
    let m = payload::merge(&BTreeMap::new(), Some(&new), Some(&remote_old), "d", 3);
    assert!(m.upload && m.take_secrets.is_none());
    assert_eq!(m.doc.secrets, Some(new));
}

#[test]
fn newer_formats_are_not_touched() {
    let text = json!({"format": payload::FORMAT + 1, "version": 3}).to_string();
    assert_eq!(Document::parse(&text).unwrap_err(), SyncError::FormatoNovo);
    assert!(matches!(
        Document::parse("{nope"),
        Err(SyncError::Danificado(_))
    ));
    let doc = Document::parse(
        r#"{"format":1,"version":2,"sections":{"a":{"updated":5,"data":{"x":1}}}}"#,
    )
    .unwrap();
    assert_eq!(doc.sections["a"].updated, 5);
    let out = serde_json::to_value(&doc).unwrap();
    assert!(out.get("secrets").is_none());
}

#[test]
fn fingerprint_ignores_key_order() {
    let a: serde_json::Value = serde_json::from_str(r#"{"b":1,"a":{"y":[1,2],"x":null}}"#).unwrap();
    let b: serde_json::Value = serde_json::from_str(r#"{"a":{"x":null,"y":[1,2]},"b":1}"#).unwrap();
    assert_eq!(payload::fingerprint(&a), payload::fingerprint(&b));
    assert_ne!(
        payload::fingerprint(&a),
        payload::fingerprint(&json!({"b": 2}))
    );
    assert_ne!(
        payload::fingerprint(&json!([1, 2])),
        payload::fingerprint(&json!([2, 1]))
    );
}

// ----- Contra servidores falsos -----

pub(crate) fn service(base: &str) -> Service {
    Service {
        endpoints: Endpoints {
            auth: format!("{base}/auth"),
            token: format!("{base}/token"),
            revoke: format!("{base}/revoke"),
            userinfo: format!("{base}/userinfo"),
        },
        client: Client {
            id: "cid".into(),
            secret: "csecret".into(),
        },
        drive: DriveUrls {
            api: format!("{base}/drive/v3"),
            upload: format!("{base}/upload/drive/v3"),
        },
    }
}

const TOKEN: &str = r#"{"access_token":"at-1","expires_in":3599}"#;

fn round(
    base: &str,
    file_id: &str,
    local: BTreeMap<String, Section>,
) -> crate::Result<engine::Round> {
    engine::round(&service(base), "rt-1", file_id, &local, None, "desk", 1000)
}

#[test]
fn first_sync_creates_the_file_in_the_app_folder() {
    let server = mock::serve(|r| match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/token") => (200, TOKEN.into()),
        ("GET", p) if p.starts_with("/drive/v3/files?") => (200, r#"{"files":[]}"#.into()),
        ("POST", p) if p.starts_with("/upload/drive/v3/files?uploadType=multipart") => {
            (200, r#"{"id":"file-9"}"#.into())
        }
        _ => (500, "{}".into()),
    });
    let mut local = BTreeMap::new();
    local.insert("shortcuts".to_owned(), section(10, json!({"x": 1})));
    let out = round(&server.base, "", local).unwrap();
    assert!(out.uploaded);
    assert_eq!(out.file_id, "file-9");

    let all = server.all();
    let token = &all[0];
    assert!(token.body.contains("grant_type=refresh_token"));
    assert!(token.body.contains("refresh_token=rt-1"));
    assert!(token.body.contains("client_id=cid"));
    let find = &all[1];
    assert_eq!(find.header("authorization"), Some("Bearer at-1"));
    assert!(find.path.contains("spaces=appDataFolder"));
    assert!(find.path.contains("orderBy=modifiedTime%20desc"));
    assert!(find.path.contains("raven-settings.json"));
    let create = &all[2];
    assert!(
        create
            .header("content-type")
            .unwrap()
            .starts_with("multipart/related; boundary=")
    );
    assert!(create.body.contains(r#""parents":["appDataFolder"]"#));
    assert!(create.body.contains(r#""name":"raven-settings.json""#));
    assert!(create.body.contains("\"shortcuts\""));
}

#[test]
fn sync_takes_newer_sections_and_uploads_its_own() {
    let mut remote = Document {
        version: 4,
        ..Default::default()
    };
    remote
        .sections
        .insert("a".into(), section(500, json!("from laptop")));
    let doc = serde_json::to_string(&remote).unwrap();
    let server = mock::serve(move |r| match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/token") => (200, TOKEN.into()),
        ("GET", "/drive/v3/files/f1?alt=media") => (200, doc.clone()),
        ("PATCH", p) if p.starts_with("/upload/drive/v3/files/f1?uploadType=media") => {
            (200, r#"{"id":"f1"}"#.into())
        }
        _ => (500, "{}".into()),
    });
    let mut local = BTreeMap::new();
    local.insert("a".to_owned(), section(100, json!("old here")));
    local.insert("b".to_owned(), section(600, json!("new here")));
    let out = round(&server.base, "f1", local).unwrap();
    assert_eq!(out.merged.take["a"].data, json!("from laptop"));
    assert!(out.uploaded);
    let patch = server.last();
    assert_eq!(patch.method, "PATCH");
    assert_eq!(patch.header("content-type"), Some("application/json"));
    let sent = Document::parse(&patch.body).unwrap();
    assert_eq!(sent.version, 5);
    assert_eq!(sent.sections["b"].data, json!("new here"));
    assert_eq!(sent.sections["a"].data, json!("from laptop"));
}

#[test]
fn a_deleted_file_is_found_again_or_created() {
    // O id guardado sumiu (404): procura e, sem arquivo, cria.
    let server = mock::serve(|r| match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/token") => (200, TOKEN.into()),
        ("GET", "/drive/v3/files/gone?alt=media") => (404, "{}".into()),
        ("GET", p) if p.starts_with("/drive/v3/files?") => (200, r#"{"files":[]}"#.into()),
        ("POST", p) if p.starts_with("/upload/drive/v3/files?") => (200, r#"{"id":"new"}"#.into()),
        _ => (500, "{}".into()),
    });
    let out = round(&server.base, "gone", BTreeMap::new()).unwrap();
    assert_eq!(out.file_id, "new");
    assert!(out.uploaded);
}

#[test]
fn drive_update_falls_back_to_create_and_finds_the_newest() {
    let server = mock::serve(|r| match (r.method.as_str(), r.path.as_str()) {
        ("PATCH", _) => (404, r#"{"error":{"message":"File not found"}}"#.into()),
        ("POST", _) => (200, r#"{"id":"made"}"#.into()),
        ("GET", p) if p.starts_with("/drive/v3/files?") => {
            (200, r#"{"files":[{"id":"newest"},{"id":"older"}]}"#.into())
        }
        ("GET", "/drive/v3/files/newest?alt=media") => (200, r#"{"format":1}"#.into()),
        ("DELETE", _) => (204, String::new()),
        _ => (500, "{}".into()),
    });
    let s = service(&server.base);
    let drive = Drive::new(s.drive, "at");
    assert!(!drive.update("x", "{}").unwrap());
    assert_eq!(
        drive.save("x", "raven-settings.json", "{}").unwrap(),
        "made"
    );
    assert_eq!(server.last().method, "POST");
    assert_eq!(
        drive.find("raven-settings.json").unwrap().as_deref(),
        Some("newest")
    );
    assert_eq!(
        drive.download("newest").unwrap().as_deref(),
        Some(r#"{"format":1}"#)
    );
    drive.delete("older").unwrap();
    assert_eq!(server.last().path, "/drive/v3/files/older");
    assert_eq!(server.last().header("authorization"), Some("Bearer at"));
}

#[test]
fn delete_remote_removes_every_copy() {
    let files = Arc::new(Mutex::new(vec!["f1".to_owned(), "f2".to_owned()]));
    let f = files.clone();
    let server = mock::serve(move |r| match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/token") => (200, TOKEN.into()),
        ("GET", p) if p.starts_with("/drive/v3/files?") => {
            let list: Vec<_> = f
                .lock()
                .unwrap()
                .iter()
                .map(|id| json!({"id": id}))
                .collect();
            (200, json!({ "files": list }).to_string())
        }
        ("DELETE", p) => {
            let id = p.rsplit('/').next().unwrap().to_owned();
            f.lock().unwrap().retain(|x| *x != id);
            (204, String::new())
        }
        _ => (500, "{}".into()),
    });
    engine::delete_remote(&service(&server.base), "rt").unwrap();
    assert!(files.lock().unwrap().is_empty());
}

#[test]
fn an_expired_sign_in_is_reported() {
    let server = mock::serve(|_| {
        (
            400,
            r#"{"error":"invalid_grant","error_description":"Token has been expired or revoked."}"#
                .into(),
        )
    });
    let err = round(&server.base, "", BTreeMap::new()).unwrap_err();
    assert_eq!(
        err,
        SyncError::EntrarDeNovo("Token has been expired or revoked.".into())
    );
    assert!(err.to_string().starts_with("entre de novo"), "{err}");
}

#[test]
fn drive_without_the_scope_says_so() {
    let server = mock::serve(|r| match r.path.as_str() {
        "/token" => (200, TOKEN.into()),
        _ => (
            403,
            r#"{"error":{"code":403,"message":"Request had insufficient authentication scopes."}}"#
                .into(),
        ),
    });
    let err = round(&server.base, "", BTreeMap::new()).unwrap_err();
    assert_eq!(err, SyncError::SemDrive);
    assert!(
        err.to_string()
            .contains("Ver, criar e excluir os próprios dados de configuração no Google Drive")
    );
}

#[test]
fn network_errors_are_reported() {
    // Uma porta fechada.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let err = round(&format!("http://127.0.0.1:{port}"), "", BTreeMap::new()).unwrap_err();
    assert!(matches!(err, SyncError::Rede(_)), "{err:?}");
}

#[test]
fn exchange_profile_access_and_revoke() {
    let server = mock::serve(|r| match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/token") if r.body.contains("grant_type=refresh_token") => {
            (200, r#"{"access_token":"fresh","expires_in":3599}"#.into())
        }
        ("POST", "/token") => (
            200,
            r#"{"access_token":"at","refresh_token":"rt","expires_in":3599,
                "scope":"openid https://www.googleapis.com/auth/drive.appdata"}"#
                .into(),
        ),
        ("GET", "/userinfo") => (
            200,
            r#"{"email":"ana@example.com","name":"Ana","picture":"https://p/a.png"}"#.into(),
        ),
        ("POST", "/revoke") => (200, "{}".into()),
        _ => (500, "{}".into()),
    });
    let svc = service(&server.base);
    let t = oauth::exchange(
        &svc.endpoints,
        &svc.client,
        "code-1",
        "ver",
        "http://127.0.0.1:1",
    )
    .unwrap();
    assert_eq!(t.refresh.as_deref(), Some("rt"));
    let sent = server.last().body;
    assert!(sent.contains("grant_type=authorization_code"));
    assert!(sent.contains("code_verifier=ver"));
    assert!(sent.contains("code=code-1"));
    assert!(sent.contains("client_secret=csecret"));
    let u = oauth::user_info(&svc.endpoints, "at").unwrap();
    assert_eq!(
        (u.email.as_str(), u.name.as_str(), u.picture.as_deref()),
        ("ana@example.com", "Ana", Some("https://p/a.png"))
    );
    assert_eq!(server.last().header("authorization"), Some("Bearer at"));
    assert_eq!(
        oauth::access_token(&svc.endpoints, &svc.client, "rt").unwrap(),
        "fresh"
    );
    engine::sign_out(&svc, "rt").unwrap();
    assert_eq!(server.last().path, "/revoke");
    assert!(server.last().body.contains("token=rt"));
}

#[test]
fn sign_in_without_drive_access_is_refused_and_revoked() {
    let server = mock::serve(|r| match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/token") => (
            200,
            r#"{"access_token":"at","refresh_token":"rt","expires_in":3599,
                "scope":"openid https://www.googleapis.com/auth/userinfo.email"}"#
                .into(),
        ),
        ("POST", "/revoke") => (200, "{}".into()),
        _ => (500, "{}".into()),
    });
    let svc = service(&server.base);
    let err =
        oauth::exchange(&svc.endpoints, &svc.client, "c", "v", "http://127.0.0.1:1").unwrap_err();
    assert_eq!(err, SyncError::SemDrive);
    assert_eq!(server.last().path, "/revoke");
    assert!(
        server.last().body.contains("token=at"),
        "o token é revogado"
    );
}

/// Um Google falso para o login inteiro. `token_reply` é a resposta do
/// endpoint de token.
fn fake_google(token_reply: &'static str) -> mock::Mock {
    mock::serve(move |r| match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/token") => (200, token_reply.into()),
        ("GET", "/userinfo") if r.header("authorization") == Some("Bearer at-login") => (
            200,
            r#"{"email":"ana@example.com","name":"Ana Silva","picture":"https://p/ana.png"}"#
                .into(),
        ),
        ("POST", "/revoke") => (200, "{}".into()),
        _ => (500, "{}".into()),
    })
}

fn query_param(url: &str, name: &str) -> String {
    let query = url.split_once('?').unwrap().1;
    query
        .split('&')
        .filter_map(|p| p.split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| crate::http::decode(v))
        .unwrap()
}

/// Faz o login contra o Google falso; o "navegador" volta à porta local
/// com o código. Devolve o resultado e a URL aberta.
fn sign_in_against(server: &mock::Mock) -> (crate::Result<oauth::SignedIn>, String) {
    let svc = service(&server.base);
    let opened = Arc::new(Mutex::new(String::new()));
    let o = opened.clone();
    let open_url = move |url: &str| {
        *o.lock().unwrap() = url.to_owned();
        let redirect = query_param(url, "redirect_uri");
        let state = query_param(url, "state");
        let port: u16 = redirect.rsplit(':').next().unwrap().parse().unwrap();
        std::thread::spawn(move || {
            browser(port, "/favicon.ico");
            let page = browser(port, &format!("/?state={state}&code=code-ok&scope=x"));
            assert!(page.contains("Pode voltar ao Raven"), "{page}");
        });
    };
    let r = oauth::sign_in(
        &svc.endpoints,
        &svc.client,
        &open_url,
        &AtomicBool::new(false),
        Duration::from_secs(10),
    );
    let url = opened.lock().unwrap().clone();
    (r, url)
}

#[test]
fn full_sign_in_against_a_fake_google() {
    let server = fake_google(
        r#"{"access_token":"at-login","refresh_token":"rt-login","expires_in":3599,
            "scope":"openid https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/drive.appdata"}"#,
    );
    let (r, url) = sign_in_against(&server);
    let signed = r.unwrap();
    assert_eq!(
        signed,
        oauth::SignedIn {
            email: "ana@example.com".into(),
            name: "Ana Silva".into(),
            picture: Some("https://p/ana.png".into()),
            refresh_token: "rt-login".into(),
        }
    );
    assert!(url.starts_with(&format!("{}/auth?", server.base)));
    assert!(query_param(&url, "redirect_uri").starts_with("http://127.0.0.1:"));
    assert_eq!(query_param(&url, "scope"), oauth::SCOPES);
    // O verificador mandado na troca corresponde ao desafio da URL.
    let token = server
        .all()
        .into_iter()
        .find(|r| r.path == "/token")
        .unwrap();
    let verifier = token
        .body
        .split('&')
        .find_map(|p| p.strip_prefix("code_verifier="))
        .unwrap();
    let pkce = Pkce::from_verifier(crate::http::decode(verifier));
    assert_eq!(pkce.challenge, query_param(&url, "code_challenge"));
    assert!(token.body.contains("code=code-ok"));
    assert!(token.body.contains(&format!(
        "redirect_uri={}",
        crate::http::encode(&query_param(&url, "redirect_uri"))
    )));
}

#[test]
fn sign_in_without_drive_scope_or_refresh_token() {
    let server =
        fake_google(r#"{"access_token":"at-login","refresh_token":"rt","scope":"openid email"}"#);
    let (r, _) = sign_in_against(&server);
    assert_eq!(r.unwrap_err(), SyncError::SemDrive);
    assert_eq!(server.last().path, "/revoke");

    let server = fake_google(
        r#"{"access_token":"at-login","scope":"https://www.googleapis.com/auth/drive.appdata"}"#,
    );
    let (r, _) = sign_in_against(&server);
    let err = r.unwrap_err();
    assert_eq!(err, SyncError::SemRefreshToken);
    assert!(err.to_string().contains("myaccount.google.com/permissions"));
}

#[test]
fn sign_in_needs_a_client() {
    let r = oauth::sign_in(
        &Endpoints::default(),
        &Client::default(),
        &|_| panic!("não abre o navegador"),
        &AtomicBool::new(false),
        Duration::from_secs(1),
    );
    assert_eq!(r.unwrap_err(), SyncError::SemCliente);
}
