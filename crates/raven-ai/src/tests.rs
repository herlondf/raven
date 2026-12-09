use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::*;
use crate::secrets::Scanner;

/// Um servidor de modelo falso, local: responde cada requisição com
/// `route(método, caminho, corpo)` -> (status, tipo, pedaços); os pedaços
/// são escritos um a um, então o cliente vê uma transmissão. Guarda os
/// corpos recebidos.
pub(crate) struct Fake {
    pub base: String,
    pub bodies: Arc<Mutex<Vec<(String, Value)>>>,
}

pub(crate) fn serve(
    route: impl Fn(&str, &str, &Value) -> (u16, &'static str, Vec<String>) + Send + 'static,
) -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let log = bodies.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let mut parts = line.split_whitespace();
            let method = parts.next().unwrap_or_default().to_owned();
            let path = parts.next().unwrap_or_default().to_owned();
            let mut len = 0;
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                    break;
                }
                if let Some((k, v)) = h.trim_end().split_once(':')
                    && k.eq_ignore_ascii_case("content-length")
                {
                    len = v.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0; len];
            let _ = reader.read_exact(&mut body);
            let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let (status, kind, chunks) = route(&method, &path, &body);
            log.lock().unwrap().push((path, body));
            let head =
                format!("HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nConnection: close\r\n\r\n");
            let _ = stream.write_all(head.as_bytes());
            for c in chunks {
                let _ = stream.write_all(c.as_bytes());
                let _ = stream.flush();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    });
    Fake { base, bodies }
}

fn ollama() -> Fake {
    serve(|method, path, body| match (method, path) {
        ("GET", "/api/tags") => (
            200,
            "application/json",
            vec![
                json!({"models": [{"name": "llama3.1:8b"}, {"name": "qwen2.5-coder"}]}).to_string(),
            ],
        ),
        ("POST", "/api/chat") if body["model"] == "missing" => (
            404,
            "application/json",
            vec![r#"{"error":"model 'missing' not found"}"#.into()],
        ),
        ("POST", "/api/chat") => {
            let words = ["Adds ", "a login ", "form."];
            let mut out: Vec<String> = words
                .iter()
                .map(|w| {
                    json!({"message": {"role": "assistant", "content": w}, "done": false})
                        .to_string()
                        + "\n"
                })
                .collect();
            out.push(json!({"message": {"content": ""}, "done": true}).to_string() + "\n");
            (200, "application/x-ndjson", out)
        }
        _ => (404, "text/plain", vec!["no".into()]),
    })
}

#[test]
fn ollama_streams_the_answer_and_lists_models() {
    let fake = ollama();
    let p = Provider::Ollama {
        url: format!("{}/", fake.base),
        model: "llama3.1:8b".into(),
    };
    assert_eq!(
        models(&p).unwrap(),
        vec!["llama3.1:8b".to_owned(), "qwen2.5-coder".to_owned()]
    );
    assert_eq!(
        test(&p).unwrap(),
        Check::Models(vec!["llama3.1:8b".into(), "qwen2.5-coder".into()])
    );
    let mut pieces = Vec::new();
    let cancel = AtomicBool::new(false);
    let prompt = Prompt::new("Be brief.", "Explain");
    let out = complete(&p, &prompt, &cancel, &mut |t| pieces.push(t.to_owned())).unwrap();
    assert_eq!(out, "Adds a login form.");
    assert_eq!(pieces, ["Adds ", "a login ", "form."]);
    let (path, body) = fake.bodies.lock().unwrap().last().cloned().unwrap();
    assert_eq!(path, "/api/chat");
    assert_eq!(body["stream"], true);
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(body["messages"][1]["content"], "Explain");

    let missing = Provider::Ollama {
        url: fake.base.clone(),
        model: "missing".into(),
    };
    match complete(&missing, &prompt, &cancel, &mut |_| {}) {
        Err(AiError::Http { status, detail }) => {
            assert_eq!(status, 404);
            assert!(detail.contains("not found"), "{detail}");
        }
        other => panic!("{other:?}"),
    }
    let no_model = Provider::Ollama {
        url: fake.base.clone(),
        model: " ".into(),
    };
    assert_eq!(
        complete(&no_model, &prompt, &cancel, &mut |_| {}),
        Err(AiError::Missing("o modelo"))
    );
}

#[test]
fn openai_compatible_servers_stream_events() {
    let fake = serve(|method, path, body| match (method, path) {
        ("GET", "/v1/models") => (
            200,
            "application/json",
            vec![json!({"data": [{"id": "local-model"}]}).to_string()],
        ),
        ("POST", "/v1/chat/completions") if body["model"] == "plain" => (
            200,
            "application/json",
            vec![json!({"choices": [{"message": {"content": "All at once"}}]}).to_string()],
        ),
        ("POST", "/v1/chat/completions") => {
            let mut out: Vec<String> = ["Hel", "lo"]
                .iter()
                .map(|t| {
                    format!(
                        "data: {}\n\n",
                        json!({"choices": [{"delta": {"content": t}}]})
                    )
                })
                .collect();
            out.push(": keep-alive\n\n".into());
            out.push("data: [DONE]\n\n".into());
            (200, "text/event-stream", out)
        }
        _ => (
            401,
            "application/json",
            vec![r#"{"error":{"message":"bad key"}}"#.into()],
        ),
    });
    let p = Provider::OpenAi {
        url: format!("{}/v1", fake.base),
        key: String::new(),
        model: "local-model".into(),
    };
    assert_eq!(models(&p).unwrap(), vec!["local-model".to_owned()]);
    let cancel = AtomicBool::new(false);
    let mut seen = String::new();
    let out = complete(&p, &Prompt::new("", "Hi"), &cancel, &mut |t| {
        seen.push_str(t)
    })
    .unwrap();
    assert_eq!((out.as_str(), seen.as_str()), ("Hello", "Hello"));
    let (_, body) = fake.bodies.lock().unwrap().last().cloned().unwrap();
    // No system message when there is none.
    assert_eq!(body["messages"].as_array().unwrap().len(), 1);

    let plain = Provider::OpenAi {
        url: format!("{}/v1", fake.base),
        key: "k".into(),
        model: "plain".into(),
    };
    assert_eq!(
        complete(&plain, &Prompt::new("", "Hi"), &cancel, &mut |_| {}).unwrap(),
        "All at once"
    );
    let wrong = Provider::OpenAi {
        url: format!("{}/nope", fake.base),
        key: String::new(),
        model: "x".into(),
    };
    match complete(&wrong, &Prompt::new("", "Hi"), &cancel, &mut |_| {}) {
        Err(AiError::Http {
            status: 401,
            detail,
        }) => assert_eq!(detail, "bad key"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn unreachable_servers_and_cancelling() {
    let p = Provider::Ollama {
        url: "http://127.0.0.1:1".into(),
        model: "m".into(),
    };
    assert!(matches!(models(&p), Err(AiError::Connect { .. })));
    let fake = ollama();
    let p = Provider::Ollama {
        url: fake.base.clone(),
        model: "m".into(),
    };
    let cancel = AtomicBool::new(true);
    assert_eq!(
        complete(&p, &Prompt::new("", "x"), &cancel, &mut |_| {}),
        Err(AiError::Cancelled)
    );
}

#[cfg(unix)]
#[test]
fn command_tools_get_the_prompt_on_stdin() {
    let cancel = AtomicBool::new(false);
    let p = Provider::Command {
        command: "tr a-z A-Z".into(),
    };
    let mut seen = String::new();
    let out = complete(&p, &Prompt::new("sys", "hello"), &cancel, &mut |t| {
        seen.push_str(t)
    })
    .unwrap();
    assert_eq!(out, "SYS\n\nHELLO");
    assert_eq!(seen, out);
    let failing = Provider::Command {
        command: "echo oops >&2; exit 3".into(),
    };
    match complete(&failing, &Prompt::new("", "x"), &cancel, &mut |_| {}) {
        Err(AiError::Failed { detail, .. }) => assert_eq!(detail, "oops"),
        other => panic!("{other:?}"),
    }
    let silent = Provider::Command {
        command: "cat >/dev/null".into(),
    };
    assert_eq!(
        complete(&silent, &Prompt::new("", "x"), &cancel, &mut |_| {}),
        Err(AiError::Empty)
    );
    assert!(matches!(
        test(&Provider::Command {
            command: "sh -c true".into()
        }),
        Ok(Check::Program(_))
    ));
    assert!(
        test(&Provider::Command {
            command: "no-such-tool-xyz".into()
        })
        .is_err()
    );
    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let slow = Provider::Command {
        command: "sleep 5".into(),
    };
    assert_eq!(
        complete(&slow, &Prompt::new("", "x"), &cancel, &mut |_| {}),
        Err(AiError::Cancelled)
    );
}

#[test]
fn says_where_data_goes() {
    let ollama = |url: &str| Provider::Ollama {
        url: url.into(),
        model: "m".into(),
    };
    let openai = |url: &str| Provider::OpenAi {
        url: url.into(),
        key: String::new(),
        model: "m".into(),
    };
    let cmd = |c: &str| Provider::Command { command: c.into() };
    assert!(ollama("http://localhost:11434").destination().is_local());
    assert!(ollama("http://127.0.0.1:11434").destination().is_local());
    assert!(
        openai("http://192.168.1.20:1234/v1")
            .destination()
            .is_local()
    );
    assert!(openai("http://[::1]:8080/v1").destination().is_local());
    assert!(openai("http://gpu-box:8000/v1").destination().is_local());
    assert_eq!(
        openai("https://api.openai.com/v1").destination(),
        Destination::Remote {
            name: "OpenAI".into()
        }
    );
    assert_eq!(
        openai("https://llm.example.com/v1").destination(),
        Destination::Remote {
            name: "llm.example.com".into()
        }
    );
    assert_eq!(
        cmd("claude -p").destination(),
        Destination::Tool {
            program: "claude".into(),
            service: Some("Anthropic".into())
        }
    );
    assert_eq!(
        cmd("/usr/bin/codex exec -").destination(),
        Destination::Tool {
            program: "codex".into(),
            service: Some("OpenAI".into())
        }
    );
    assert_eq!(
        cmd("my-tool").destination(),
        Destination::Tool {
            program: "my-tool".into(),
            service: None
        }
    );
    assert!(cmd("ollama run llama3").destination().is_local());
}

#[test]
fn reads_json_out_of_chatty_answers() {
    let want = json!({"author": "Ana"});
    for text in [
        r#"{"author": "Ana"}"#,
        "```json\n{\"author\": \"Ana\"}\n```",
        "Sure! Here are the filters:\n```\n{\"author\": \"Ana\"}\n```\nLet me know if…",
        "The filters are {\"author\": \"Ana\"} — hope that helps.",
        "<think>The user wants {author}…</think>\n{\"author\": \"Ana\"}",
        "Using {braces} in prose first, then {\"author\": \"Ana\"} trailing",
        "```json\n{\"author\": \"Ana\"}",
    ] {
        assert_eq!(json::extract(text), Some(want.clone()), "{text}");
    }
    // Braces inside strings do not end the object.
    assert_eq!(
        json::extract(r#"x {"message": "use } and {", "n": 1} y"#),
        Some(json!({"message": "use } and {", "n": 1}))
    );
    assert_eq!(json::extract("[1, 2] and more"), Some(json!([1, 2])));
    assert_eq!(json::extract("no json here"), None);
    assert_eq!(json::extract("{broken"), None);
}

#[test]
fn strips_thinking_and_caps() {
    assert_eq!(strip_thinking("<think>hmm</think>\nAnswer"), "Answer");
    assert_eq!(strip_thinking("<think>still going"), "");
    assert!(is_thinking("<think>still"));
    assert!(!is_thinking("<think>a</think> b"));
    let (text, cut) = cap_bytes("one\ntwo\nthree\n", 9);
    assert!(cut);
    assert_eq!(text, "one\ntwo\n[… cortado: longo demais]\n");
    assert_eq!(cap("short", 1), ("short".into(), false));
    let long = "linha\n".repeat(400);
    let (text, cut) = cap(&long, 1);
    assert!(cut && text.len() <= 1024 + 40, "{}", text.len());
    assert!(text.ends_with("linha\n[… cortado: longo demais]\n"));
}

fn scanner() -> Scanner {
    Scanner::default()
}

#[test]
fn secrets_are_masked_before_sending() {
    let key = "AKIA".to_owned() + "QWERTYUIOPASDFGH";
    let diff = format!(
        "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1 +1,2 @@\n fn a() {{}}\n+let key = \"{key}\";\n\
diff --git a/.env b/.env\nnew file mode 100644\n--- /dev/null\n+++ b/.env\n@@ -0,0 +1 @@\n+PASSWORD=hunter2\n\
diff --git a/b.rs b/b.rs\n--- a/b.rs\n+++ b/b.rs\n@@ -1 +1 @@\n-old\n+new\n"
    );
    let r = redact::redact(&scanner(), "", &diff);
    assert!(!r.text.contains(&key), "{}", r.text);
    assert!(!r.text.contains("hunter2"), "{}", r.text);
    assert!(
        r.text
            .contains("+[segredo mascarado pelo Raven: Chave de acesso AWS]"),
        "{}",
        r.text
    );
    assert!(r.text.contains("+new") && r.text.contains(" fn a() {}"));
    assert_eq!(r.masked, 2);
    assert_eq!(r.kinds.len(), 2, "{:?}", r.kinds);
    // Plain text is scanned too.
    let r = redact::redact(&scanner(), "notes.txt", &format!("token {key}\nfine\n"));
    assert_eq!(
        r.text,
        "[segredo mascarado pelo Raven: Chave de acesso AWS]\nfine\n"
    );
    let r = redact::redact(&scanner(), "", "nothing secret\n");
    assert_eq!((r.masked, r.text.as_str()), (0, "nothing secret\n"));
}

#[test]
fn gemini_models_are_chat_models_by_bare_name() {
    let list = [
        "models/gemini-2.5-flash",
        "models/text-embedding-004",
        "models/gemini-embedding-001",
        "gemini-2.5-pro",
        "models/gemini-2.5-flash-image",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(
        super::gemini_chat_models(list),
        ["gemini-2.5-flash", "gemini-2.5-pro"]
    );
}

#[test]
fn sensitive_files_are_masked_whole() {
    let r = redact::redact(&scanner(), "app/.env", "PORT=3000\nKEY=abc\n");
    assert_eq!(
        r.text,
        "[mascarado pelo Raven: Arquivo de ambiente]\n[mascarado pelo Raven: Arquivo de ambiente]\n"
    );
    assert_eq!(r.kinds, ["Arquivo de ambiente"]);
    let long = format!("{}\nok\n", "a".repeat(5000));
    let r = redact::redact(&scanner(), "", &long);
    assert_eq!(r.text, "[linha longa omitida]\nok\n");
}

#[test]
fn known_values_are_masked() {
    let text = "curl -H 'X-Token: s3cr3t-long' https://x?k=abc&p=s3cr3t";
    let out = redact::mask_values(
        text,
        &[
            ("TOKEN", "s3cr3t-long"),
            ("PASS", "s3cr3t"),
            ("SHORT", "abc"),
        ],
    );
    assert_eq!(
        out,
        "curl -H 'X-Token: [segredo mascarado: {{TOKEN}}]' https://x?k=abc&p=[segredo mascarado: {{PASS}}]"
    );
    let owned = vec![("A".to_owned(), String::new())];
    assert_eq!(redact::mask_values("sem nada", &owned), "sem nada");
}

#[test]
fn auth_headers_are_masked() {
    let text = "GET /x HTTP/1.1\r\nauthorization: Bearer abc.def\r\nAccept: */*\r\n  Cookie: a=1; b=2\nSet-Cookie: s=9; HttpOnly\nX-API-KEY:k123\nx-auth-token: t\nProxy-Authorization: Basic Zm9v\nX-Cookie-Free: fica\n";
    let out = redact::mask_headers(text);
    assert_eq!(
        out,
        "GET /x HTTP/1.1\r\nauthorization: [segredo mascarado]\r\nAccept: */*\r\n  Cookie: [segredo mascarado]\nSet-Cookie: [segredo mascarado]\nX-API-KEY:[segredo mascarado]\nx-auth-token: [segredo mascarado]\nProxy-Authorization: [segredo mascarado]\nX-Cookie-Free: fica\n"
    );
    let json =
        r#"{"headers": {"Authorization": "Bearer \"x\" y", "x-api-key" : "k", "accept": "json"}}"#;
    assert_eq!(
        redact::mask_headers(json),
        r#"{"headers": {"Authorization": "[segredo mascarado]", "x-api-key" : "[segredo mascarado]", "accept": "json"}}"#
    );
}

#[test]
fn errors_read_in_portuguese() {
    assert_eq!(AiError::Cancelled.to_string(), "cancelado");
    assert_eq!(AiError::Empty.to_string(), "a resposta veio vazia");
    assert_eq!(
        AiError::Connect {
            url: "http://x".into(),
            detail: "recusado".into()
        }
        .to_string(),
        "não foi possível conectar a http://x: recusado"
    );
    assert_eq!(
        AiError::Missing("o modelo").to_string(),
        "falta informar o modelo"
    );
}
