//! Fluxo do assistente com um provedor falso (compatível com OpenAI, sem streaming):
//! lê o workspace, pede OK para criar uma requisição, cria, responde e desfaz.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use raven_ai::Provider;
use raven_core::Session;
use raven_mcp::assistant::{Assistant, Event, Setup};
use serde_json::{Value, json};

/// Servidor que devolve as respostas na ordem e guarda os pedidos recebidos.
fn fake(answers: Vec<Value>) -> (String, Arc<Mutex<Vec<Value>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen2 = seen.clone();
    std::thread::spawn(move || {
        let mut answers = answers.into_iter();
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut len = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line.is_empty() {
                    break;
                }
                if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; len];
            reader.read_exact(&mut body).unwrap();
            seen2
                .lock()
                .unwrap()
                .push(serde_json::from_slice(&body).unwrap_or(Value::Null));
            let answer = answers.next().unwrap_or(json!({})).to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                answer.len(),
                answer
            )
            .unwrap();
        }
    });
    (url, seen)
}

fn call(id: &str, name: &str, args: Value) -> Value {
    json!({ "choices": [{ "finish_reason": "tool_calls", "message": { "role": "assistant", "content": null,
        "tool_calls": [{ "id": id, "type": "function", "function": { "name": name, "arguments": args.to_string() } }] } }] })
}

fn text(t: &str) -> Value {
    json!({ "choices": [{ "finish_reason": "stop", "message": { "role": "assistant", "content": t } }] })
}

#[tokio::test(flavor = "multi_thread")]
async fn le_pede_ok_cria_e_desfaz() {
    let dir = std::env::temp_dir().join(format!("raven-assist-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let session = Session::new();
    session.create_workspace(&dir, "Teste").unwrap();
    session
        .save_environment(&raven_core::Environment {
            name: "dev".into(),
            variables: vec![raven_core::EnvVar {
                key: "token".into(),
                value: "segredo-123456".into(),
                secret: true,
            }],
        })
        .unwrap();

    let (url, seen) = fake(vec![
        call("c1", "list_collections", json!({})),
        call(
            "c2",
            "create_request",
            json!({ "folder": "", "request": { "name": "Saúde", "method": "GET", "url": "https://x.test/health" } }),
        ),
        text("Criei a requisição **Saúde**."),
    ]);
    let events = Arc::new(Mutex::new(Vec::<Event>::new()));
    let ev = events.clone();
    let assistant = Assistant::new(
        session.clone(),
        Arc::new(move |e| ev.lock().unwrap().push(e)),
    );
    let setup = Setup {
        provider: Provider::OpenAi {
            url,
            key: String::new(),
            model: "falso".into(),
        },
        lang: "pt".into(),
        max_kb: 48,
    };

    assistant
        .send(
            setup.clone(),
            "crie uma requisição de saúde; o token é segredo-123456".into(),
            vec![],
        )
        .await;
    let card = {
        let ev = events.lock().unwrap();
        assert!(ev.iter().any(|e| matches!(e, Event::Tool { name, status, .. } if name == "list_collections" && *status == "ok")));
        ev.iter()
            .find_map(|e| match e {
                Event::Card { id, name, .. } if name == "create_request" => Some(id.clone()),
                _ => None,
            })
            .expect("cartão de criar")
    };
    // Nada criado antes do OK.
    assert!(session.tree().unwrap().is_empty());

    assistant.decide(setup.clone(), &card, true).await;
    assert_eq!(session.tree().unwrap().len(), 1);
    {
        let ev = events.lock().unwrap();
        assert!(
            ev.iter().any(
                |e| matches!(e, Event::CardState { state, undo: true, .. } if *state == "done")
            )
        );
        let answer: String = ev
            .iter()
            .filter_map(|e| match e {
                Event::Text { delta } => Some(delta.as_str()),
                _ => None,
            })
            .collect();
        assert!(answer.contains("Saúde"), "{answer}");
        assert!(matches!(ev.last(), Some(Event::Done)));
    }

    // O segredo nunca saiu: nem na mensagem do usuário.
    let sent = serde_json::to_string(&*seen.lock().unwrap()).unwrap();
    assert!(!sent.contains("segredo-123456"), "vazou: {sent}");
    assert!(sent.contains("segredo mascarado"));
    // As ferramentas escondidas não vão para o modelo.
    assert!(!sent.contains("\"open_workspace\""));

    assistant.undo(&card).unwrap();
    assert!(session.tree().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
