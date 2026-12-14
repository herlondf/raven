//! Ferramentas MCP. Cada uma chama a Session; a tela acompanha pelos eventos.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use indexmap::IndexMap;
use raven_core::monitor::MonitorConfig;
use raven_core::{
    Auth, Body, EnvVar, Environment, Example, Request, Scripts, SendOutcome, Session,
};
use serde_json::{Value, json};

pub const INSTRUCTIONS: &str = "Raven é um cliente de API desktop. Estas ferramentas controlam o app aberto: \
tudo que você fizer aparece na tela. Caminhos de requisição são relativos a collections/ \
(ex.: usuarios/criar.yaml). Variáveis usam {{nome}} e vêm do ambiente ativo. \
Fluxo típico: workspace_info → list_collections → open_request → send_request.";

/// Corpo de resposta maior que isso volta cortado.
const BODY_LIMIT: usize = 64 * 1024;

pub enum CallError {
    Unknown,
    Failed(String),
}

impl<E: std::fmt::Display> From<E> for CallError {
    fn from(e: E) -> Self {
        CallError::Failed(e.to_string())
    }
}

type R = Result<Value, CallError>;

fn tool(name: &str, title: &str, description: &str, props: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": props,
            "required": required,
            "additionalProperties": false,
        },
    })
}

fn auth_schema() -> Value {
    json!({
        "type": "object",
        "description": "Autenticação. type: inherit (usa a da pasta), none, bearer {token}, basic {username, password}, api_key {key, value, in: header|query}, oauth2 {grant: client_credentials|password|authorization_code, token_url, client_id, client_secret, scope, username, password, auth_url, redirect_uri}. authorization_code abre o login no navegador de quem usa o app (PKCE) e recebe o código em redirect_uri (padrão http://127.0.0.1:7779/callback; precisa ser 127.0.0.1/localhost); o token é renovado com refresh token. awsv4 {access_key, secret_key, region, service, session_token} assina com AWS Signature V4; digest {username, password} responde ao desafio do servidor (MD5/SHA-256); oauth1 {consumer_key, consumer_secret, token, token_secret, realm} assina com HMAC-SHA1. Aceita {{variaveis}}; prefira guardar segredos em variáveis secretas do ambiente.",
        "properties": {
            "type": { "type": "string", "enum": ["inherit", "none", "bearer", "basic", "api_key", "oauth2", "awsv4", "digest", "oauth1"] },
            "token": { "type": "string" },
            "username": { "type": "string" },
            "password": { "type": "string" },
            "key": { "type": "string" },
            "value": { "type": "string" },
            "in": { "type": "string", "enum": ["header", "query"] },
            "grant": { "type": "string", "enum": ["client_credentials", "password", "authorization_code"] },
            "auth_url": { "type": "string" },
            "redirect_uri": { "type": "string" },
            "token_url": { "type": "string" },
            "client_id": { "type": "string" },
            "client_secret": { "type": "string" },
            "scope": { "type": "string" },
            "access_key": { "type": "string" },
            "secret_key": { "type": "string" },
            "region": { "type": "string" },
            "service": { "type": "string", "description": "Serviço AWS: s3, execute-api, lambda..." },
            "session_token": { "type": "string" },
            "consumer_key": { "type": "string" },
            "consumer_secret": { "type": "string" },
            "token_secret": { "type": "string" },
            "realm": { "type": "string" }
        },
        "required": ["type"]
    })
}

fn request_schema() -> Value {
    json!({
        "type": "object",
        "description": "Requisição no formato do Raven.",
        "properties": {
            "name": { "type": "string" },
            "method": { "type": "string", "description": "GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS" },
            "url": { "type": "string", "description": "Aceita {{variaveis}} e :parametros no caminho (/users/:id)." },
            "path_params": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Valores dos :parametros do caminho, ex.: {\"id\": \"7\"}" },
            "docs": { "type": "string", "description": "Documentação em Markdown (aparece na aba Docs e na página gerada)." },
            "headers": { "type": "object", "additionalProperties": { "type": "string" } },
            "body": {
                "type": "object",
                "description": "Só um campo: json (texto), text, form (objeto), multipart (objeto; arquivo = {file: caminho}), binary (caminho de arquivo) ou graphql ({query, variables (JSON em texto)}).",
                "properties": {
                    "json": { "type": "string" },
                    "graphql": {
                        "type": "object",
                        "properties": {
                            "query": { "type": "string" },
                            "variables": { "type": "string", "description": "JSON; aceita {{variaveis}}" },
                            "operation_name": { "type": "string" }
                        }
                    },
                    "text": { "type": "string" },
                    "form": { "type": "object", "additionalProperties": { "type": "string" } },
                    "multipart": { "type": "object" },
                    "binary": { "type": "string", "description": "Caminho do arquivo enviado como bytes crus (relativo ao workspace ou absoluto); Content-Type pela extensão." }
                }
            },
            "scripts": {
                "type": "object",
                "description": "JavaScript. API: req, res, env, vars, expect, test, console, pm.*",
                "properties": { "pre": { "type": "string" }, "post": { "type": "string" } }
            },
            "auth": auth_schema(),
            "options": {
                "type": "object",
                "description": "Rede só desta requisição (ausente = padrão do workspace).",
                "properties": {
                    "timeout_ms": { "type": "integer" },
                    "follow_redirects": { "type": "boolean" },
                    "verify_tls": { "type": "boolean", "description": "false aceita certificado inválido" }
                }
            }
        }
    })
}

pub fn list() -> Vec<Value> {
    let s = |d: &str| json!({ "type": "string", "description": d });
    let path = s("Caminho relativo a collections/, ex.: usuarios/criar.yaml");
    vec![
        tool(
            "workspace_info",
            "Workspace aberto",
            "Mostra o workspace aberto, os ambientes e o ambiente ativo.",
            json!({}),
            &[],
        ),
        tool(
            "open_workspace",
            "Abrir workspace",
            "Abre uma pasta de workspace (com raven.yaml).",
            json!({ "path": s("Caminho absoluto da pasta") }),
            &["path"],
        ),
        tool(
            "create_workspace",
            "Criar workspace",
            "Cria um workspace novo numa pasta e abre.",
            json!({ "path": s("Caminho absoluto da pasta"), "name": s("Nome do workspace") }),
            &["path", "name"],
        ),
        tool(
            "list_collections",
            "Listar collections",
            "Árvore de pastas e requisições do workspace.",
            json!({}),
            &[],
        ),
        tool(
            "open_request",
            "Abrir requisição",
            "Abre a requisição numa aba visível e devolve o conteúdo.",
            json!({ "path": path }),
            &["path"],
        ),
        tool(
            "create_request",
            "Criar requisição",
            "Cria uma requisição numa pasta e abre na tela. Devolve o caminho.",
            json!({ "folder": s("Pasta de destino; \"\" = raiz"), "request": request_schema() }),
            &["request"],
        ),
        tool(
            "edit_request",
            "Editar requisição",
            "Altera campos de uma requisição salva e abre na tela. Só os campos enviados mudam; headers é substituído inteiro.",
            json!({ "path": path, "changes": request_schema() }),
            &["path", "changes"],
        ),
        tool(
            "docs",
            "Documentação",
            "Documentação em Markdown de uma pasta (\"\" = workspace inteiro) ou requisição: método, URL, descrição, auth, parâmetros, headers (sem segredos), corpo e respostas de exemplo. file grava em disco (.html vira página pronta, outra extensão grava o Markdown). set_folder_docs troca o texto da própria pasta antes de gerar. A descrição de uma requisição muda com edit_request (campo docs).",
            json!({
                "target": s("Pasta ou requisição, ex.: loja-api"),
                "file": s("Caminho para gravar (.html ou .md)"),
                "set_folder_docs": s("Novo Markdown da pasta target")
            }),
            &[],
        ),
        tool(
            "git",
            "Git do workspace",
            "Git da pasta do workspace (usa o git da máquina). action: status (branch, arquivos mudados, commits recentes), diff (file: caminho relativo ao workspace, contra o último commit) ou commit (message; files opcional, senão tudo do workspace). Não faz push.",
            json!({
                "action": { "type": "string", "enum": ["status", "diff", "commit"] },
                "file": { "type": "string" },
                "message": { "type": "string" },
                "files": { "type": "array", "items": { "type": "string" } }
            }),
            &["action"],
        ),
        tool(
            "compare_responses",
            "Comparar respostas",
            "Compara duas respostas: a mesma requisição em dois ambientes (environments: [a, b], manda as duas) ou dois itens do histórico (history_ids: [a, b]). Devolve status, tempos, headers diferentes e o diff do corpo (estilo diff -u). JSON é comparado sem ligar para a ordem das chaves.",
            json!({
                "path": path,
                "request": request_schema(),
                "environments": { "type": "array", "items": { "type": "string" }, "description": "Dois ambientes" },
                "history_ids": { "type": "array", "items": { "type": "integer" }, "description": "Dois ids do histórico (ver history)" }
            }),
            &[],
        ),
        tool(
            "stream_open",
            "Abrir WebSocket/SSE",
            "Abre uma conexão que fica aberta: WebSocket (método WS ou URL ws://, wss://) ou Server-Sent Events (método SSE). Usa headers, auth e variáveis como uma requisição. Devolve o id (o caminho da requisição, ou avulsa:N). A tela mostra a linha do tempo.",
            json!({ "path": path, "request": request_schema() }),
            &[],
        ),
        tool(
            "stream_send",
            "Mandar mensagem (WebSocket)",
            "Manda um texto pela conexão WebSocket aberta.",
            json!({ "id": s("Id da conexão (de stream_open)"), "text": s("Mensagem (texto ou JSON); aceita {{variaveis}}") }),
            &["id", "text"],
        ),
        tool(
            "stream_messages",
            "Mensagens da conexão",
            "Mensagens recebidas e mandadas (dir: in, out, info, error). Sem id, lista as conexões. Com wait_ms, espera chegar algo novo depois de after.",
            json!({ "id": s("Id da conexão"), "after": { "type": "integer", "description": "Só as com seq maior que este" }, "wait_ms": { "type": "integer", "description": "Espera até este tempo por mensagem nova (máx. 30000)" } }),
            &[],
        ),
        tool(
            "stream_close",
            "Fechar conexão",
            "Fecha a conexão WebSocket/SSE.",
            json!({ "id": s("Id da conexão") }),
            &["id"],
        ),
        tool(
            "graphql_schema",
            "Schema GraphQL",
            "Busca o schema de um endpoint GraphQL por introspecção (com headers, auth e ambiente da requisição) e devolve em SDL. Passe path de uma requisição salva ou url.",
            json!({ "path": path, "url": s("URL do endpoint, se não houver path (aceita {{variaveis}})") }),
            &[],
        ),
        tool(
            "cookies",
            "Cookies",
            "Lista os cookies guardados no workspace (os servidores mandam em Set-Cookie; voltam sozinhos nas próximas requisições). Valores aparecem.",
            json!({}),
            &[],
        ),
        tool(
            "delete_cookies",
            "Apagar cookies",
            "Apaga cookies: de um domínio (e opcionalmente um nome), ou todos se não passar domínio.",
            json!({ "domain": s("ex.: api.exemplo.com"), "name": s("Nome do cookie") }),
            &[],
        ),
        tool(
            "import_curl",
            "Importar curl",
            "Cria uma requisição a partir de um comando curl (como o \"Copy as cURL\" do navegador) e abre na tela.",
            json!({ "curl": s("O comando curl inteiro"), "folder": s("Pasta onde salvar (\"\" = raiz)"), "name": s("Nome (opcional; padrão: método e caminho)") }),
            &["curl"],
        ),
        tool(
            "generate_code",
            "Gerar código",
            "Gera código que faz a requisição, com o ambiente ativo, headers da pasta e auth aplicados. lang: curl, fetch, python, go ou rust.",
            json!({ "path": path, "lang": { "type": "string", "enum": ["curl", "fetch", "python", "go", "rust"] } }),
            &["path", "lang"],
        ),
        tool(
            "set_folder_auth",
            "Auth da pasta",
            "Define a autenticação de uma pasta (\"\" = raiz das collections). Vale para as requisições e subpastas que não definem a própria. auth null tira.",
            json!({ "folder": s("Caminho da pasta, ex.: loja-api"), "auth": auth_schema() }),
            &["folder"],
        ),
        tool(
            "delete_item",
            "Apagar",
            "Apaga uma requisição ou pasta (vai para a lixeira; restore_item desfaz com o trash_id devolvido).",
            json!({ "path": path }),
            &["path"],
        ),
        tool(
            "list_variables",
            "Ver variáveis",
            "Lista as variáveis que valem para uma requisição (ou para uma avulsa, sem path), com o valor efetivo e a origem: workspace < pasta < ambiente ativo < script. Segredos vêm mascarados.",
            json!({ "path": path }),
            &[],
        ),
        tool(
            "restore_item",
            "Desfazer apagar",
            "Volta da lixeira um item apagado.",
            json!({ "trash_id": s("Id devolvido por delete_item") }),
            &["trash_id"],
        ),
        tool(
            "move_item",
            "Mover",
            "Move uma requisição ou pasta para dentro de outra pasta (\"\" = raiz).",
            json!({ "path": path, "folder": s("Pasta de destino") }),
            &["path", "folder"],
        ),
        tool(
            "duplicate_item",
            "Duplicar",
            "Cria uma cópia ao lado, com \" (cópia)\" no nome.",
            json!({ "path": path }),
            &["path"],
        ),
        tool(
            "create_folder",
            "Criar pasta",
            "Cria uma pasta. Devolve o caminho.",
            json!({ "parent": s("Pasta-mãe; \"\" = raiz"), "name": s("Nome") }),
            &["name"],
        ),
        tool(
            "list_environments",
            "Listar ambientes",
            "Nomes dos ambientes e qual está ativo.",
            json!({}),
            &[],
        ),
        tool(
            "get_environment",
            "Ver ambiente",
            "Variáveis de um ambiente. Valores secretos voltam mascarados.",
            json!({ "name": s("Nome do ambiente") }),
            &["name"],
        ),
        tool(
            "set_environment",
            "Trocar ambiente",
            "Troca o ambiente ativo. Sem name (ou vazio) fica sem ambiente.",
            json!({ "name": s("Nome do ambiente") }),
            &[],
        ),
        tool(
            "set_variable",
            "Definir variável",
            "Cria ou altera uma variável de um ambiente (cria o ambiente se não existir).",
            json!({ "environment": s("Nome do ambiente"), "key": s("Nome da variável"), "value": s("Valor"), "secret": { "type": "boolean", "description": "Guarda fora do git" } }),
            &["environment", "key", "value"],
        ),
        tool(
            "send_request",
            "Enviar requisição",
            "Dispara uma requisição salva (path) ou avulsa (request) com o ambiente ativo, mostra na tela e devolve status, headers, corpo e testes.",
            json!({ "path": path, "request": request_schema() }),
            &[],
        ),
        tool(
            "run_collection",
            "Rodar collection",
            "Roda os testes de uma pasta (ou de tudo) e devolve o relatório. Com dados (lista de objetos ou um CSV/JSON), cada linha vira uma volta e suas colunas viram variáveis. Pode gravar relatório JUnit/HTML.",
            json!({
                "target": s("Pasta ou requisição; \"\" = tudo"),
                "environment": s("Ambiente; padrão = ativo"),
                "data": { "type": "array", "items": { "type": "object" }, "description": "Uma linha por volta, ex.: [{\"id\": 1}, {\"id\": 2}]" },
                "data_file": s("Caminho absoluto de um .csv ou .json com os dados"),
                "iterations": { "type": "integer", "description": "Voltas sem dados (padrão 1)" },
                "delay_ms": { "type": "integer", "description": "Espera entre requisições" },
                "bail": { "type": "boolean", "description": "Para na primeira falha" },
                "report_file": s("Grava o relatório neste caminho absoluto"),
                "report_format": { "type": "string", "enum": ["junit", "html", "json"], "description": "Padrão: pela extensão (.xml = junit, .html, .json)" }
            }),
            &[],
        ),
        tool(
            "import_postman",
            "Importar do Postman",
            "Importa um JSON exportado do Postman (collection v2.1 ou ambiente).",
            json!({ "file": s("Caminho absoluto do .json"), "into": s("Pasta de destino; \"\" = raiz") }),
            &["file"],
        ),
        tool(
            "import_file",
            "Importar arquivo",
            "Importa e descobre o formato sozinho: Postman (collection ou ambiente), OpenAPI 3 / Swagger 2 (JSON ou YAML), Insomnia (v4 ou v5), HAR, ou a pasta de uma collection do Bruno (a que tem bruno.json).",
            json!({ "file": s("Caminho absoluto do arquivo (ou da pasta do Bruno)"), "into": s("Pasta de destino; \"\" = raiz") }),
            &["file"],
        ),
        tool(
            "export_openapi",
            "Exportar OpenAPI",
            "Gera OpenAPI 3.0 (YAML) de uma pasta (ou de tudo): caminhos, parâmetros, corpos, respostas dos exemplos e auth. Com file, grava; sem, devolve o texto.",
            json!({ "target": s("Pasta; \"\" = tudo"), "file": s("Caminho absoluto para gravar (.yaml)") }),
            &[],
        ),
        tool(
            "save_example",
            "Salvar exemplo",
            "Guarda uma resposta de exemplo numa requisição (o mock responde com ela; mesmo nome substitui). Corpo e headers aceitam templates: {{request.params.id}}, {{request.query.x}}, {{request.headers.x}}, {{request.body.campo.sub}}, {{request.method}}, {{$uuid}}, {{$isoTimestamp}}, {{$randomInt}}... when escolhe o exemplo pela requisição (tudo precisa bater; \"*\" = só existir); sem when é o padrão. delay_ms atrasa a resposta.",
            json!({
                "path": path,
                "name": s("Nome do exemplo"),
                "status": { "type": "integer" },
                "headers": { "type": "object", "additionalProperties": { "type": "string" } },
                "body": s("Corpo"),
                "when": {
                    "type": "object",
                    "description": "Regras, ex.: {\"params\": {\"id\": \"0\"}} ou {\"headers\": {\"X-Plano\": \"gold\"}, \"body\": \"texto que o corpo contém\"}",
                    "properties": {
                        "params": { "type": "object", "additionalProperties": { "type": "string" } },
                        "query": { "type": "object", "additionalProperties": { "type": "string" } },
                        "headers": { "type": "object", "additionalProperties": { "type": "string" } },
                        "body": { "type": "string" }
                    }
                },
                "delay_ms": { "type": "integer" }
            }),
            &["path", "name", "body"],
        ),
        tool(
            "start_mock",
            "Ligar mock",
            "Sobe o mock server em 127.0.0.1 respondendo com os exemplos salvos.",
            json!({ "port": { "type": "integer", "description": "Padrão: a do raven.yaml ou uma livre" } }),
            &[],
        ),
        tool(
            "stop_mock",
            "Desligar mock",
            "Para o mock server.",
            json!({}),
            &[],
        ),
        tool(
            "start_webhook",
            "Ligar webhook",
            "Sobe um receptor de webhooks em 127.0.0.1.",
            json!({ "port": { "type": "integer" } }),
            &[],
        ),
        tool(
            "stop_webhook",
            "Desligar webhook",
            "Para o receptor de webhooks.",
            json!({}),
            &[],
        ),
        tool(
            "list_webhook_events",
            "Webhooks recebidos",
            "Chamadas recebidas pelo webhook, mais recentes primeiro.",
            json!({ "limit": { "type": "integer" } }),
            &[],
        ),
        tool(
            "list_monitors",
            "Listar monitors",
            "Monitors do workspace: as 5 últimas rodadas e estatísticas das guardadas (uptime %, tempo médio, p50, p95 e, por requisição, falhas e p95, pior primeiro).",
            json!({}),
            &[],
        ),
        tool(
            "save_monitor",
            "Salvar monitor",
            "Cria ou altera um monitor (roda uma pasta a cada intervalo enquanto o app está aberto).",
            json!({ "name": s("Nome"), "target": s("Pasta; \"\" = tudo"), "environment": s("Ambiente"), "interval_secs": { "type": "integer", "minimum": 5 }, "enabled": { "type": "boolean" } }),
            &["name", "interval_secs"],
        ),
        tool(
            "delete_monitor",
            "Apagar monitor",
            "Remove um monitor.",
            json!({ "name": s("Nome") }),
            &["name"],
        ),
        tool(
            "run_monitor",
            "Rodar monitor",
            "Roda um monitor agora.",
            json!({ "name": s("Nome") }),
            &["name"],
        ),
        tool(
            "history",
            "Histórico",
            "Últimas requisições enviadas neste workspace.",
            json!({ "limit": { "type": "integer" } }),
            &[],
        ),
        tool(
            "set_recording_mode",
            "Modo gravação",
            "Liga ou desliga o modo gravação (esconde tokens e caminhos da tela).",
            json!({ "enabled": { "type": "boolean" } }),
            &["enabled"],
        ),
    ]
}

fn str_arg<'a>(args: &'a Value, k: &str) -> Option<&'a str> {
    args.get(k).and_then(Value::as_str)
}

fn need<'a>(args: &'a Value, k: &str) -> Result<&'a str, CallError> {
    str_arg(args, k).ok_or_else(|| CallError::Failed(format!("falta o argumento {k}")))
}

fn port_arg(args: &Value) -> Result<Option<u16>, CallError> {
    match args.get("port").and_then(Value::as_u64) {
        None => Ok(None),
        Some(p) if p <= u16::MAX as u64 => Ok(Some(p as u16)),
        Some(p) => Err(CallError::Failed(format!("porta inválida: {p}"))),
    }
}

fn parse_request(v: &Value) -> Result<Request, CallError> {
    let mut req: Request = serde_json::from_value(v.clone())
        .map_err(|e| CallError::Failed(format!("requisição inválida: {e}")))?;
    req.method = req.method.to_uppercase();
    Ok(req)
}

pub async fn call(session: &Arc<Session>, name: &str, args: Value) -> R {
    let s = session;
    match name {
        "workspace_info" => Ok(json!({ "workspace": s.info(), "recording": s.recording() })),
        "open_workspace" => {
            Ok(json!({ "workspace": s.open_workspace(&PathBuf::from(need(&args, "path")?))? }))
        }
        "create_workspace" => Ok(json!({
            "workspace": s.create_workspace(&PathBuf::from(need(&args, "path")?), need(&args, "name")?)?
        })),
        "list_collections" => Ok(json!({ "tree": s.tree()? })),
        "open_request" => {
            let path = need(&args, "path")?;
            Ok(json!({ "path": path, "request": s.open_request(path)? }))
        }
        "create_request" => {
            let folder = str_arg(&args, "folder").unwrap_or("");
            let mut req = parse_request(args.get("request").unwrap_or(&Value::Null))?;
            if req.name.is_empty() {
                req.name = "Nova requisição".into();
            }
            let path = s.create_request(folder, &req)?;
            s.open_request(&path)?;
            Ok(json!({ "path": path }))
        }
        "edit_request" => {
            let path = need(&args, "path")?;
            let changes = args.get("changes").cloned().unwrap_or(json!({}));
            let mut req = s.read_request(path)?;
            if let Some(v) = changes.get("name").and_then(Value::as_str) {
                req.name = v.into();
            }
            if let Some(v) = changes.get("method").and_then(Value::as_str) {
                req.method = v.to_uppercase();
            }
            if let Some(v) = changes.get("url").and_then(Value::as_str) {
                req.url = v.into();
            }
            if let Some(v) = changes.get("path_params") {
                req.path_params = if v.is_null() {
                    Default::default()
                } else {
                    serde_json::from_value(v.clone())?
                };
            }
            if let Some(v) = changes.get("headers") {
                req.headers = serde_json::from_value::<IndexMap<String, String>>(v.clone())?;
            }
            if let Some(v) = changes.get("body") {
                req.body = if v.is_null() {
                    None
                } else {
                    Some(serde_json::from_value::<Body>(v.clone())?)
                };
            }
            if let Some(v) = changes.get("scripts") {
                let mut sc = req.scripts.unwrap_or_default();
                let new: Scripts = serde_json::from_value(v.clone())?;
                if new.pre.is_some() {
                    sc.pre = new.pre.filter(|p| !p.is_empty());
                }
                if new.post.is_some() {
                    sc.post = new.post.filter(|p| !p.is_empty());
                }
                req.scripts = (!sc.is_empty()).then_some(sc);
            }
            if let Some(v) = changes.get("options") {
                req.options = if v.is_null() {
                    Default::default()
                } else {
                    serde_json::from_value(v.clone())?
                };
            }
            if let Some(v) = changes.get("auth") {
                req.auth = if v.is_null() {
                    None
                } else {
                    Some(serde_json::from_value::<Auth>(v.clone())?)
                };
            }
            s.save_request(path, &req)?;
            s.open_request(path)?;
            Ok(json!({ "path": path, "request": req }))
        }
        "cookies" => Ok(json!({ "cookies": s.cookies() })),
        "delete_cookies" => {
            let n = s.delete_cookies(str_arg(&args, "domain"), str_arg(&args, "name"));
            Ok(json!({ "deleted": n }))
        }
        "import_curl" => {
            let mut req = raven_core::curl::parse(need(&args, "curl")?)?;
            if let Some(n) = str_arg(&args, "name").filter(|n| !n.is_empty()) {
                req.name = n.into();
            }
            let path = s.create_request(str_arg(&args, "folder").unwrap_or(""), &req)?;
            s.open_request(&path)?;
            Ok(json!({ "path": path, "request": req }))
        }
        "docs" => {
            let target = str_arg(&args, "target").unwrap_or("");
            if let Some(d) = str_arg(&args, "set_folder_docs") {
                let mut cfg = s.folder_config(target)?;
                cfg.docs = Some(d.to_string()).filter(|d| !d.trim().is_empty());
                s.save_folder_config(target, &cfg)?;
            }
            if let Some(f) = str_arg(&args, "file") {
                s.export_docs(target, std::path::Path::new(f))?;
                return Ok(json!({ "file": f }));
            }
            let g = s.docs(target)?;
            Ok(json!({ "title": g.title, "markdown": g.markdown }))
        }
        "git" => match str_arg(&args, "action").unwrap_or("status") {
            "status" => Ok(serde_json::to_value(s.git_status()?).unwrap_or_default()),
            "diff" => {
                let file = str_arg(&args, "file")
                    .ok_or_else(|| CallError::Failed("informe file".into()))?;
                let lines = s.git_diff(file)?;
                let c = raven_core::diff::Comparison {
                    a: side("HEAD"),
                    b: side("disco"),
                    headers: Vec::new(),
                    added: lines
                        .iter()
                        .filter(|l| l.op == raven_core::diff::Op::Add)
                        .count(),
                    removed: lines
                        .iter()
                        .filter(|l| l.op == raven_core::diff::Op::Del)
                        .count(),
                    same: false,
                    body: lines,
                };
                Ok(
                    json!({ "added": c.added, "removed": c.removed, "diff": raven_core::diff::unified(&c, 400) }),
                )
            }
            "commit" => {
                let message = str_arg(&args, "message")
                    .ok_or_else(|| CallError::Failed("informe message".into()))?;
                let files: Vec<String> = args
                    .get("files")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(json!({ "commit": s.git_commit(message, &files)? }))
            }
            other => Err(CallError::Failed(format!("action desconhecida: {other}"))),
        },
        "compare_responses" => {
            let c = if let Some(ids) = args.get("history_ids").and_then(Value::as_array) {
                let id = |i: usize| ids.get(i).and_then(Value::as_i64);
                let (Some(a), Some(b)) = (id(0), id(1)) else {
                    return Err(CallError::Failed("history_ids precisa de dois ids".into()));
                };
                s.compare_history(a, b, true)?
            } else if let Some(envs) = args.get("environments").and_then(Value::as_array) {
                let env = |i: usize| envs.get(i).and_then(Value::as_str);
                let (Some(a), Some(b)) = (env(0), env(1)) else {
                    return Err(CallError::Failed(
                        "environments precisa de dois nomes".into(),
                    ));
                };
                let path = str_arg(&args, "path");
                let req = match (path, args.get("request")) {
                    (Some(p), _) => s.read_request(p)?,
                    (None, Some(r)) => parse_request(r)?,
                    _ => return Err(CallError::Failed("informe path ou request".into())),
                };
                s.compare_environments(path, req, a, b, true).await?
            } else {
                return Err(CallError::Failed(
                    "passe environments ou history_ids".into(),
                ));
            };
            Ok(json!({
                "same": c.same,
                "a": c.a,
                "b": c.b,
                "headers": c.headers,
                "added": c.added,
                "removed": c.removed,
                "diff": raven_core::diff::unified(&c, 300),
            }))
        }
        "stream_open" => {
            let path = str_arg(&args, "path");
            let req = match (path, args.get("request")) {
                (Some(p), _) => s.read_request(p)?,
                (None, Some(r)) => parse_request(r)?,
                _ => return Err(CallError::Failed("informe path ou request".into())),
            };
            Ok(json!({ "stream": s.stream_open(path, req).await? }))
        }
        "stream_send" => {
            let id = need(&args, "id")?;
            let sent = s.stream_send(id, need(&args, "text")?)?;
            Ok(json!({ "sent": sent }))
        }
        "stream_messages" => {
            let Some(id) = str_arg(&args, "id") else {
                return Ok(json!({ "streams": s.streams() }));
            };
            let after = args.get("after").and_then(Value::as_u64).unwrap_or(0);
            let wait = args
                .get("wait_ms")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(30_000);
            let start = std::time::Instant::now();
            loop {
                let msgs = s.stream_messages(id, after)?;
                if !msgs.is_empty() || start.elapsed().as_millis() as u64 >= wait {
                    return Ok(json!({ "stream": s.stream_info(id), "messages": msgs }));
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        }
        "stream_close" => Ok(json!({ "closed": s.stream_close(need(&args, "id")?) })),
        "graphql_schema" => {
            let path = str_arg(&args, "path");
            let req = match (path, str_arg(&args, "url")) {
                (Some(p), _) => s.read_request(p)?,
                (None, Some(u)) => Request {
                    url: u.into(),
                    ..Default::default()
                },
                _ => return Err(CallError::Failed("passe path ou url".into())),
            };
            let data = s.graphql_schema(path, req).await?;
            Ok(json!({ "sdl": raven_core::graphql::sdl(&data) }))
        }
        "generate_code" => {
            let path = need(&args, "path")?;
            let req = s.read_request(path)?;
            let code = s
                .generate_code(Some(path), req, need(&args, "lang")?)
                .await?;
            Ok(json!({ "code": code }))
        }
        "set_folder_auth" => {
            let folder = args.get("folder").and_then(Value::as_str).unwrap_or("");
            let mut cfg = s.folder_config(folder)?;
            cfg.auth = match args.get("auth") {
                None | Some(Value::Null) => None,
                Some(v) => Some(serde_json::from_value::<Auth>(v.clone())?),
            };
            s.save_folder_config(folder, &cfg)?;
            Ok(json!({ "folder": folder, "auth": cfg.auth }))
        }
        "delete_item" => {
            let path = need(&args, "path")?;
            let id = s.delete(path)?;
            Ok(json!({ "deleted": path, "trash_id": id }))
        }
        "list_variables" => {
            let vars: Vec<Value> = s
                .variables(str_arg(&args, "path"))?
                .into_iter()
                .map(|v| {
                    json!({
                        "key": v.key,
                        "value": if v.secret { "••••••".to_string() } else { v.value },
                        "source": v.source,
                        "secret": v.secret,
                    })
                })
                .collect();
            Ok(json!({ "variables": vars }))
        }
        "restore_item" => Ok(json!({ "path": s.restore(need(&args, "trash_id")?)? })),
        "move_item" => Ok(
            json!({ "path": s.move_item(need(&args, "path")?, str_arg(&args, "folder").unwrap_or(""))? }),
        ),
        "duplicate_item" => Ok(json!({ "path": s.duplicate(need(&args, "path")?)? })),
        "create_folder" => {
            let parent = str_arg(&args, "parent").unwrap_or("");
            Ok(json!({ "path": s.create_folder(parent, need(&args, "name")?)? }))
        }
        "list_environments" => {
            Ok(json!({ "environments": s.environments()?, "active": s.active_environment() }))
        }
        "get_environment" => {
            let mut env = s.read_environment(need(&args, "name")?)?;
            for v in env.variables.iter_mut().filter(|v| v.secret) {
                v.value = "••••••".into();
            }
            Ok(json!({ "environment": env }))
        }
        "set_environment" => {
            let name = str_arg(&args, "name").filter(|n| !n.is_empty());
            s.set_active_environment(name)?;
            Ok(json!({ "active": name }))
        }
        "set_variable" => {
            let env_name = need(&args, "environment")?;
            let key = need(&args, "key")?;
            let value = need(&args, "value")?;
            let mut env = if s.environments()?.iter().any(|e| e == env_name) {
                s.read_environment(env_name)?
            } else {
                Environment {
                    name: env_name.into(),
                    variables: Vec::new(),
                }
            };
            let secret = args.get("secret").and_then(Value::as_bool);
            match env.variables.iter_mut().find(|v| v.key == key) {
                Some(v) => {
                    v.value = value.into();
                    if let Some(sec) = secret {
                        v.secret = sec;
                    }
                }
                None => env.variables.push(EnvVar {
                    key: key.into(),
                    value: value.into(),
                    secret: secret.unwrap_or(false),
                }),
            }
            s.save_environment(&env)?;
            Ok(json!({ "environment": env_name, "key": key }))
        }
        "send_request" => {
            let outcome = if let Some(path) = str_arg(&args, "path") {
                s.open_request(path)?;
                s.send_path(path).await?
            } else if let Some(r) = args.get("request") {
                s.send(None, parse_request(r)?).await
            } else {
                return Err(CallError::Failed("informe path ou request".into()));
            };
            Ok(outcome_json(&outcome))
        }
        "run_collection" => {
            let target = str_arg(&args, "target").unwrap_or("");
            let mut opts = raven_core::RunOptions {
                environment: str_arg(&args, "environment").map(String::from),
                iterations: args
                    .get("iterations")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize),
                delay_ms: args.get("delay_ms").and_then(Value::as_u64).unwrap_or(0),
                bail: args.get("bail").and_then(Value::as_bool).unwrap_or(false),
                ..Default::default()
            };
            if let Some(d) = args.get("data").filter(|d| !d.is_null()) {
                opts.data =
                    raven_core::data::parse(&d.to_string()).map_err(raven_core::Error::Other)?;
            } else if let Some(f) = str_arg(&args, "data_file") {
                opts.data = raven_core::data::load(Path::new(f))?;
            }
            let report = s.run_with(target, &opts).await?;
            let mut out = json!({ "report": report });
            if let Some(f) = str_arg(&args, "report_file") {
                let fmt = str_arg(&args, "report_format").unwrap_or(if f.ends_with(".html") {
                    "html"
                } else if f.ends_with(".json") {
                    "json"
                } else {
                    "junit"
                });
                s.export_run(Path::new(f), fmt)?;
                out["report_file"] = json!(f);
            }
            Ok(out)
        }
        "import_postman" => {
            let into = str_arg(&args, "into").unwrap_or("");
            Ok(json!({ "report": s.import_postman(&PathBuf::from(need(&args, "file")?), into)? }))
        }
        "import_file" => {
            let into = str_arg(&args, "into").unwrap_or("");
            Ok(json!({ "report": s.import_file(&PathBuf::from(need(&args, "file")?), into)? }))
        }
        "export_openapi" => {
            let (yaml, warnings) = s.export_openapi(str_arg(&args, "target").unwrap_or(""))?;
            match str_arg(&args, "file") {
                Some(f) => {
                    std::fs::write(f, &yaml).map_err(|e| CallError::Failed(format!("{f}: {e}")))?;
                    Ok(json!({ "file": f, "bytes": yaml.len(), "warnings": warnings }))
                }
                None => Ok(json!({ "openapi": yaml, "warnings": warnings })),
            }
        }
        "save_example" => {
            let path = need(&args, "path")?;
            let ex = Example {
                name: need(&args, "name")?.into(),
                status: args.get("status").and_then(Value::as_u64).unwrap_or(200) as u16,
                headers: args
                    .get("headers")
                    .map(|h| serde_json::from_value(h.clone()))
                    .transpose()?
                    .unwrap_or_default(),
                body: need(&args, "body")?.into(),
                when: args
                    .get("when")
                    .filter(|w| !w.is_null())
                    .map(|w| serde_json::from_value::<raven_core::ExampleWhen>(w.clone()))
                    .transpose()?
                    .filter(|w| !w.is_empty()),
                delay_ms: args
                    .get("delay_ms")
                    .and_then(Value::as_u64)
                    .filter(|d| *d > 0),
            };
            let req = s.save_example(path, ex)?;
            Ok(
                json!({ "path": path, "examples": req.examples.iter().map(|e| &e.name).collect::<Vec<_>>() }),
            )
        }
        "start_mock" => Ok(json!({ "mock": s.start_mock(port_arg(&args)?).await? })),
        "stop_mock" => Ok(json!({ "mock": s.stop_mock()? })),
        "start_webhook" => Ok(json!({ "webhook": s.start_webhook(port_arg(&args)?).await? })),
        "stop_webhook" => Ok(json!({ "webhook": s.stop_webhook() })),
        "list_webhook_events" => {
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
            let events: Vec<_> = s.webhook_events().into_iter().take(limit).collect();
            Ok(json!({ "status": s.webhook_status(), "events": events }))
        }
        "list_monitors" => {
            // Estatísticas inteiras; das rodadas, só as últimas (e sem os tempos por requisição).
            let mut ms = s.monitors()?;
            for m in &mut ms {
                m.results.truncate(5);
                for r in &mut m.results {
                    r.timings.clear();
                }
            }
            Ok(json!({ "monitors": ms }))
        }
        "save_monitor" => {
            let cfg = MonitorConfig {
                name: need(&args, "name")?.into(),
                target: str_arg(&args, "target").unwrap_or("").into(),
                environment: str_arg(&args, "environment")
                    .filter(|e| !e.is_empty())
                    .map(String::from),
                interval_secs: args
                    .get("interval_secs")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| CallError::Failed("falta interval_secs".into()))?,
                enabled: args.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            };
            s.save_monitor(cfg)?;
            Ok(json!({ "monitors": s.monitors()? }))
        }
        "delete_monitor" => {
            let name = need(&args, "name")?;
            s.delete_monitor(name)?;
            Ok(json!({ "deleted": name }))
        }
        "run_monitor" => Ok(json!({ "result": s.run_monitor(need(&args, "name")?).await? })),
        "history" => {
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
            Ok(json!({ "history": s.history(limit)? }))
        }
        "set_recording_mode" => {
            let enabled = args
                .get("enabled")
                .and_then(Value::as_bool)
                .ok_or_else(|| CallError::Failed("falta enabled".into()))?;
            s.set_recording(enabled);
            Ok(json!({ "recording": enabled }))
        }
        _ => Err(CallError::Unknown),
    }
}

fn outcome_json(o: &SendOutcome) -> Value {
    let response = o.response.as_ref().map(|r| {
        let truncated = r.body.len() > BODY_LIMIT;
        let mut body = r.body.clone();
        if truncated {
            let mut cut = BODY_LIMIT;
            while !body.is_char_boundary(cut) {
                cut -= 1;
            }
            body.truncate(cut);
        }
        json!({
            "status": r.status,
            "status_text": r.status_text,
            "elapsed_ms": r.elapsed_ms,
            "size": r.size,
            "headers": r.headers,
            "body": body,
            "body_truncated": truncated,
        })
    });
    json!({
        "path": o.path,
        "name": o.name,
        "environment": o.environment,
        "sent": o.sent.as_ref().map(|s| json!({ "method": s.method, "url": s.url })),
        "response": response,
        "error": o.error,
        "tests": o.tests,
        "logs": o.logs,
        "passed": o.passed(),
    })
}

fn side(label: &str) -> raven_core::diff::Side {
    raven_core::diff::Side {
        label: label.into(),
        status: None,
        elapsed_ms: None,
        size: None,
        error: None,
    }
}
