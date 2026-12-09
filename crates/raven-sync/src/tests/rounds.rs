//! Dois computadores sincronizando por um Drive falso que guarda o arquivo.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::{cheap_kdf, mock, service};
use crate::crypto::SyncKey;
use crate::engine::{self, DEBOUNCE, Local, PULL_EVERY, RETRY, SECRETS, SyncState, due};
use crate::error::SyncError;
use crate::payload::Document;

/// Um Google com Drive de verdade em memória: um arquivo, id "f1".
fn fake_drive() -> (mock::Mock, Arc<Mutex<Option<String>>>) {
    let file: Arc<Mutex<Option<String>>> = Arc::default();
    let f = file.clone();
    let server = mock::serve(move |r| {
        let mut file = f.lock().unwrap();
        match (r.method.as_str(), r.path.as_str()) {
            ("POST", "/token") => (200, r#"{"access_token":"at","expires_in":3599}"#.into()),
            ("GET", p) if p.starts_with("/drive/v3/files?") => match &*file {
                Some(_) => (200, r#"{"files":[{"id":"f1"}]}"#.into()),
                None => (200, r#"{"files":[]}"#.into()),
            },
            ("GET", "/drive/v3/files/f1?alt=media") => match &*file {
                Some(text) => (200, text.clone()),
                None => (404, "{}".into()),
            },
            ("POST", p) if p.starts_with("/upload/drive/v3/files?uploadType=multipart") => {
                // A segunda parte do multipart é o conteúdo.
                let content = r
                    .body
                    .split("Content-Type: application/json\r\n\r\n")
                    .nth(1)
                    .and_then(|rest| rest.split("\r\n--").next())
                    .unwrap()
                    .to_owned();
                *file = Some(content);
                (200, r#"{"id":"f1"}"#.into())
            }
            ("PATCH", p) if p.starts_with("/upload/drive/v3/files/f1?uploadType=media") => {
                if file.is_none() {
                    return (404, "{}".into());
                }
                *file = Some(r.body.clone());
                (200, r#"{"id":"f1"}"#.into())
            }
            _ => (500, "{}".into()),
        }
    });
    (server, file)
}

fn sections(pairs: &[(&str, Value)]) -> BTreeMap<String, Value> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

fn local<'a>(s: &'a BTreeMap<String, Value>, key: Option<&'a SyncKey>) -> Local<'a> {
    Local {
        sections: s,
        sync_secrets: true,
        key,
    }
}

fn apply(into: &mut BTreeMap<String, Value>, from: &BTreeMap<String, Value>) {
    for (k, v) in from {
        into.insert(k.clone(), v.clone());
    }
}

#[test]
fn two_computers_sync_sections_and_sealed_secrets() {
    let (server, file) = fake_drive();
    let svc = service(&server.base);

    // Computador A: define a senha e envia tudo.
    let mut a = sections(&[
        ("prefs", json!({"theme": "dark"})),
        ("ai", json!({"provider": "openai", "api_key": "sk-A"})),
    ]);
    let key_a = SyncKey::create_with("senha-boa-1", cheap_kdf()).unwrap();
    let mut st_a = SyncState::new("pc-a");
    assert!(!st_a.notice_changes(&local(&a, Some(&key_a)), 50));
    st_a.password_set(&a, 100);
    let out = st_a
        .sync(&svc, "rt", &local(&a, Some(&key_a)), 1000)
        .unwrap();
    assert!(out.uploaded && out.apply.is_empty() && !out.needs_password());
    assert_eq!(
        (st_a.file_id.as_str(), st_a.version, st_a.last_sync),
        ("f1", 1, 1000)
    );
    let text = file.lock().unwrap().clone().unwrap();
    assert!(!text.contains("sk-A"), "segredos nunca vão abertos: {text}");
    let doc = Document::parse(&text).unwrap();
    assert_eq!(doc.device, "pc-a");
    assert_eq!(
        doc.sections["ai"].data,
        json!({"provider": "openai", "api_key": ""})
    );
    assert_eq!(doc.sections["prefs"].updated, 0);
    assert_eq!(doc.secrets.as_ref().unwrap().updated, 100);

    // Computador B, recém-logado: o sincronizado vence o que não foi tocado.
    let mut b = sections(&[
        ("prefs", json!({"theme": "light"})),
        ("ai", json!({"provider": "openai", "api_key": ""})),
    ]);
    let mut st_b = SyncState::new("pc-b");
    let out = st_b.sync(&svc, "rt", &local(&b, None), 2000).unwrap();
    assert!(!out.uploaded);
    assert_eq!(out.apply["prefs"], json!({"theme": "dark"}));
    let locked = out.locked.clone().expect("precisa da senha");
    apply(&mut b, &out.apply);
    assert!(
        !st_b.notice_changes(&local(&b, None), 2100),
        "aplicado não é mudança"
    );

    // Senha errada, depois a certa.
    assert_eq!(
        st_b.unlock(&locked, "senha-ruim", &b).unwrap_err(),
        SyncError::SenhaErrada
    );
    let un = st_b.unlock(&locked, "senha-boa-1", &b).unwrap();
    assert_eq!(un.key, key_a);
    assert_eq!(un.apply["ai"]["api_key"], "sk-A");
    apply(&mut b, &un.apply);
    let key_b = un.key;
    assert_eq!(st_b.stamps[SECRETS].updated, 100);
    assert!(!st_b.notice_changes(&local(&b, Some(&key_b)), 2200));

    // B muda o tema; A recebe.
    b.insert("prefs".into(), json!({"theme": "blue"}));
    assert!(st_b.notice_changes(&local(&b, Some(&key_b)), 3000));
    let out = st_b
        .sync(&svc, "rt", &local(&b, Some(&key_b)), 3100)
        .unwrap();
    assert!(out.uploaded);
    assert_eq!(st_b.version, 2);
    let out = st_a
        .sync(&svc, "rt", &local(&a, Some(&key_a)), 4000)
        .unwrap();
    assert!(!out.uploaded);
    assert_eq!(out.apply.keys().collect::<Vec<_>>(), ["prefs"]);
    apply(&mut a, &out.apply);
    assert_eq!(a["prefs"], json!({"theme": "blue"}));
    assert!(!st_a.notice_changes(&local(&a, Some(&key_a)), 4100));

    // A troca a chave de API; B recebe o segredo novo aberto.
    a.insert(
        "ai".into(),
        json!({"provider": "openai", "api_key": "sk-A2"}),
    );
    assert!(st_a.notice_changes(&local(&a, Some(&key_a)), 5000));
    assert!(
        st_a.sync(&svc, "rt", &local(&a, Some(&key_a)), 5100)
            .unwrap()
            .uploaded
    );
    assert!(!file.lock().unwrap().as_ref().unwrap().contains("sk-A2"));
    let out = st_b
        .sync(&svc, "rt", &local(&b, Some(&key_b)), 6000)
        .unwrap();
    assert!(!out.needs_password());
    assert_eq!(out.apply["ai"]["api_key"], "sk-A2");
    assert_eq!(out.secrets.unwrap()["/ai/api_key"], "sk-A2");
    apply(&mut b, &out.apply);
    assert!(!st_b.notice_changes(&local(&b, Some(&key_b)), 6100));

    // Nada mudou em lugar nenhum: nada sobe.
    let out = st_b
        .sync(&svc, "rt", &local(&b, Some(&key_b)), 7000)
        .unwrap();
    assert!(!out.uploaded && out.apply.is_empty());
}

#[test]
fn without_secret_sync_tokens_stay_here() {
    let (server, file) = fake_drive();
    let svc = service(&server.base);
    let key = SyncKey::create_with("senha-boa-1", cheap_kdf()).unwrap();
    let s = sections(&[("ai", json!({"api_key": "sk-x", "model": "m"}))]);
    let mut st = SyncState::new("pc");
    let l = Local {
        sections: &s,
        sync_secrets: false,
        key: Some(&key),
    };
    st.sync(&svc, "rt", &l, 10).unwrap();
    let doc = Document::parse(file.lock().unwrap().as_ref().unwrap()).unwrap();
    assert!(doc.secrets.is_none());
    assert_eq!(
        doc.sections["ai"].data,
        json!({"api_key": "", "model": "m"})
    );
    assert!(!st.stamps.contains_key(SECRETS));

    // O que vem de outro lugar sem segredos mantém o token daqui.
    let mut other = SyncState::new("outro");
    let s2 = sections(&[("ai", json!({"api_key": "", "model": "novo"}))]);
    other.notice_changes(&local(&s2, None), 20);
    other.stamps.get_mut("ai").unwrap().updated = 20;
    other.sync(&svc, "rt", &local(&s2, None), 30).unwrap();
    let out = st.sync(&svc, "rt", &l, 40).unwrap();
    assert_eq!(out.apply["ai"], json!({"api_key": "sk-x", "model": "novo"}));
    assert!(out.locked.is_none());
}

#[test]
fn stamps_reset_and_rehash() {
    let s = sections(&[("a", json!({"x": 1}))]);
    let mut st = SyncState::new("pc");
    st.file_id = "f".into();
    assert!(!st.notice_changes(&local(&s, None), 10));
    assert_eq!(st.stamps["a"].updated, 0);
    let s2 = sections(&[("a", json!({"x": 2}))]);
    assert!(st.notice_changes(&local(&s2, None), 20));
    assert_eq!(st.stamps["a"].updated, 20);
    st.rehash("a", &json!({"x": 3}));
    assert!(st.notice_changes(&local(&s2, None), 30));
    assert_eq!(st.stamps["a"].updated, 30);

    let json = serde_json::to_string(&st).unwrap();
    let back: SyncState = serde_json::from_str(&json).unwrap();
    assert_eq!(back, st);

    st.reset();
    assert_eq!(st, SyncState::new("pc"));
}

#[test]
fn timing_policy() {
    let s = Duration::from_secs;
    assert!(due(None, None, false), "a primeira vez sincroniza já");
    assert!(!due(Some(s(10)), None, false));
    assert!(due(Some(PULL_EVERY), None, false));
    assert!(!due(Some(s(10)), Some(s(1)), false), "espera o debounce");
    assert!(due(Some(s(10)), Some(DEBOUNCE), false));
    assert!(
        !due(Some(s(10)), Some(DEBOUNCE), true),
        "depois de falha, espera"
    );
    assert!(due(Some(RETRY), Some(DEBOUNCE), true));
    assert_eq!((DEBOUNCE, RETRY, PULL_EVERY), (s(5), s(60), s(900)));
}

#[test]
fn device_name_is_unique_per_computer() {
    let a = engine::device_name();
    assert!(!a.is_empty());
    assert_ne!(a, engine::device_name());
    let mut st = SyncState::default();
    let (server, _) = fake_drive();
    let s = BTreeMap::new();
    st.sync(&service(&server.base), "rt", &local(&s, None), 1)
        .unwrap();
    assert!(!st.device.is_empty());
}
