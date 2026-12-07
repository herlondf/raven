//! Testa o servidor MCP de ponta a ponta, por HTTP, como um cliente de verdade.

use std::sync::{Arc, Mutex};

use raven_core::{Event, Session};
use raven_mcp::McpServer;
use serde_json::{Value, json};

struct Client {
    http: reqwest::Client,
    url: String,
    token: String,
    next: u64,
}

impl Client {
    async fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        let res = self
            .http
            .post(&self.url)
            .bearer_auth(&self.token)
            .header("Accept", "application/json, text/event-stream")
            .json(&json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params }))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), 200);
        let v: Value = res.json().await.unwrap();
        assert_eq!(v["id"], self.next);
        v
    }

    /// Chama uma ferramenta e devolve o structuredContent. Falha se isError.
    async fn tool(&mut self, name: &str, args: Value) -> Value {
        let v = self
            .rpc("tools/call", json!({ "name": name, "arguments": args }))
            .await;
        let r = &v["result"];
        assert_eq!(r["isError"], false, "{name}: {}", r["content"][0]["text"]);
        r["structuredContent"].clone()
    }

    async fn tool_err(&mut self, name: &str, args: Value) -> String {
        let v = self
            .rpc("tools/call", json!({ "name": name, "arguments": args }))
            .await;
        assert_eq!(v["result"]["isError"], true);
        v["result"]["structuredContent"]["erro"]
            .as_str()
            .unwrap()
            .to_string()
    }
}

fn tempdir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!(
        "raven-mcp-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[tokio::test]
async fn seguranca_do_transporte() {
    let server = McpServer::start(Session::new(), 0, "segredo".into())
        .await
        .unwrap();
    let http = reqwest::Client::new();
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });

    let r = http.post(server.url()).json(&body).send().await.unwrap();
    assert_eq!(r.status(), 401, "sem token");
    let r = http
        .post(server.url())
        .bearer_auth("errado")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401, "token errado");
    let r = http
        .post(server.url())
        .bearer_auth("segredo")
        .header("Origin", "https://site-malicioso.com")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403, "origem de fora");
    let r = http
        .post(server.url())
        .bearer_auth("segredo")
        .header("Origin", "http://localhost:1420")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200, "origem local");
    let r = http
        .get(server.url())
        .bearer_auth("segredo")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 405);
    assert!(server.url().starts_with("http://127.0.0.1:"));
}

#[tokio::test]
async fn token_novo_e_aleatorio() {
    let a = raven_mcp::new_token();
    let b = raven_mcp::new_token();
    assert_eq!(a.len(), 64);
    assert_ne!(a, b);
}

#[tokio::test]
async fn fluxo_completo_pela_ia() {
    let session = Session::new();
    let events = Arc::new(Mutex::new(Vec::<String>::new()));
    let ev = events.clone();
    session.subscribe(Arc::new(move |e: &Event| {
        let v = serde_json::to_value(e).unwrap();
        ev.lock().unwrap().push(v["type"].as_str().unwrap().into());
    }));
    let server = McpServer::start(session.clone(), 0, "t".into())
        .await
        .unwrap();
    let mut c = Client {
        http: reqwest::Client::new(),
        url: server.url(),
        token: "t".into(),
        next: 0,
    };

    // Handshake
    let init = c
        .rpc(
            "initialize",
            json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "teste", "version": "1" } }),
        )
        .await;
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init["result"]["serverInfo"]["name"], "raven");
    let r = c
        .http
        .post(&c.url)
        .bearer_auth("t")
        .json(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 202);

    let tools = c.rpc("tools/list", json!({})).await;
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for expected in [
        "open_workspace",
        "list_collections",
        "open_request",
        "set_environment",
        "send_request",
        "run_collection",
        "create_request",
        "edit_request",
    ] {
        assert!(names.contains(&expected), "falta {expected}");
    }
    let unknown = c
        .rpc(
            "tools/call",
            json!({ "name": "nao_existe", "arguments": {} }),
        )
        .await;
    assert_eq!(unknown["error"]["code"], -32602);

    // Sem workspace, erro vem como resultado com isError.
    assert!(
        c.tool_err("list_collections", json!({}))
            .await
            .contains("nenhum workspace")
    );

    // Workspace + mock como API de teste.
    let dir = tempdir();
    let ws = c
        .tool("create_workspace", json!({ "path": dir, "name": "Demo" }))
        .await;
    assert_eq!(ws["workspace"]["name"], "Demo");
    let users = c.tool("create_folder", json!({ "name": "Usuários" })).await["path"]
        .as_str()
        .unwrap()
        .to_string();
    let get_path = c
        .tool(
            "create_request",
            json!({ "folder": users, "request": { "name": "Buscar usuário", "method": "get", "url": "{{base_url}}/users/:id" } }),
        )
        .await["path"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(get_path, "usuarios/buscar-usuario.yaml");
    c.tool(
        "save_example",
        json!({ "path": get_path, "name": "ok", "status": 200, "body": "{\"id\": 7, \"name\": \"Ana\"}" }),
    )
    .await;
    let mock = c.tool("start_mock", json!({})).await;
    let mock_url = mock["mock"]["url"].as_str().unwrap().to_string();
    assert_eq!(mock["mock"]["routes"][0]["pattern"], "/users/*");

    c.tool(
        "set_variable",
        json!({ "environment": "dev", "key": "base_url", "value": mock_url }),
    )
    .await;
    c.tool(
        "set_variable",
        json!({ "environment": "dev", "key": "token", "value": "abc", "secret": true }),
    )
    .await;
    let env = c.tool("get_environment", json!({ "name": "dev" })).await;
    let vars = env["environment"]["variables"].as_array().unwrap();
    assert_eq!(
        vars.iter().find(|v| v["key"] == "token").unwrap()["value"],
        "••••••",
        "segredo mascarado"
    );
    c.tool("set_environment", json!({ "name": "dev" })).await;

    c.tool(
        "edit_request",
        json!({ "path": get_path, "changes": { "url": "{{base_url}}/users/7", "scripts": { "post": "test('achou a Ana', () => expect(res.json().name).toBe('Ana'));" } } }),
    )
    .await;
    let sent = c.tool("send_request", json!({ "path": get_path })).await;
    assert_eq!(sent["response"]["status"], 200);
    assert_eq!(sent["sent"]["url"], format!("{mock_url}/users/7"));
    assert_eq!(sent["tests"][0]["passed"], true);
    assert_eq!(sent["passed"], true);

    // Requisição avulsa.
    let adhoc = c
        .tool(
            "send_request",
            json!({ "request": { "url": "{{base_url}}/nada" } }),
        )
        .await;
    assert_eq!(adhoc["response"]["status"], 404);

    let report = c.tool("run_collection", json!({ "target": users })).await;
    assert_eq!(report["report"]["passed"], true);
    assert_eq!(report["report"]["tests"], 1);

    let tree = c.tool("list_collections", json!({})).await;
    assert_eq!(tree["tree"][0]["children"][0]["path"], get_path);

    c.tool("start_webhook", json!({})).await;
    let wh_url = session.webhook_status().url.unwrap();
    reqwest::Client::new()
        .post(format!("{wh_url}/hook"))
        .body("oi")
        .send()
        .await
        .unwrap();
    let wh = c.tool("list_webhook_events", json!({})).await;
    assert_eq!(wh["events"][0]["body"], "oi");

    c.tool("set_recording_mode", json!({ "enabled": true }))
        .await;
    assert!(session.recording());

    // A tela recebe tudo o que a IA fez.
    let ev = events.lock().unwrap().clone();
    for expected in [
        "workspace_opened",
        "tree_changed",
        "open_request",
        "active_environment",
        "request_sent",
        "run_finished",
        "mock",
        "webhook_received",
        "recording_mode",
    ] {
        assert!(
            ev.iter().any(|e| e == expected),
            "faltou evento {expected}: {ev:?}"
        );
    }
    server.stop();
}
