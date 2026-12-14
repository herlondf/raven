//! Pré e pós-scripts em JavaScript (QuickJS). Ver PROPOSTA.md, seção 7.
//!
//! O script não tem disco: só a API do prelúdio (`req`, `res`, `env`, `vars`,
//! `expect`, `test`, `console`, `pm`, os globais antigos do Postman e as
//! bibliotecas embutidas de `require`). Rede só por `pm.sendRequest`, quando
//! quem chama passa um [`Host`] com `http`. Tempo e memória são limitados.
//!
//! Pacotes do Postman (`pm.require("nome")`) ficam em `<workspace>/packages/<nome>.js`
//! (a importação da exportação completa do Postman grava lá).

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::http::Response;

const PRELUDE: &str = include_str!("script/prelude.js");
const TIME_LIMIT: Duration = Duration::from_secs(5);
const MEMORY_LIMIT: usize = 64 * 1024 * 1024;
/// Pasta dos pacotes do Postman (`pm.require`), na raiz do workspace.
pub const PACKAGES_DIR: &str = "packages";

/// Bibliotecas embutidas (MIT), carregadas só quando o código parece usá-las.
struct Lib {
    name: &'static str,
    source: &'static str,
    used: fn(&str) -> bool,
}

const LIBS: &[Lib] = &[
    Lib {
        name: "crypto-js",
        source: include_str!("script/vendor/crypto-js.min.js"),
        used: |c| c.contains("CryptoJS") || c.contains("crypto-js"),
    },
    Lib {
        name: "lodash",
        source: include_str!("script/vendor/lodash.min.js"),
        used: |c| c.contains("lodash") || c.contains("_.") || c.contains("_("),
    },
    Lib {
        name: "moment",
        source: include_str!("script/vendor/moment.min.js"),
        used: |c| c.contains("moment"),
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Pre,
    Post,
}

/// A requisição como o script vê: corpo já como texto.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScriptRequest {
    pub method: String,
    pub url: String,
    pub headers: IndexMap<String, String>,
    pub body: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScriptInput<'a> {
    pub phase: Phase,
    #[serde(rename = "requestName")]
    pub request_name: &'a str,
    pub request: &'a ScriptRequest,
    pub response: Option<&'a Response>,
    pub env: &'a HashMap<String, String>,
    #[serde(rename = "envName")]
    pub env_name: Option<&'a str>,
    pub vars: &'a HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestResult {
    pub name: String,
    pub passed: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScriptOutput {
    pub request: ScriptRequest,
    /// Mudanças: `Some(valor)` grava, `None` apaga.
    pub env: IndexMap<String, Option<String>>,
    pub vars: IndexMap<String, Option<String>>,
    pub tests: Vec<TestResult>,
    pub logs: Vec<String>,
    /// Exceção do script. Os testes e mudanças até o erro continuam valendo.
    pub error: Option<String>,
    /// `pm.execution.skipRequest()` no pré-script: a requisição não sai.
    #[serde(default)]
    pub skip: bool,
}

/// Requisição pedida por `pm.sendRequest`, já normalizada pelo prelúdio.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct HttpCall {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub body: Option<String>,
    /// `formdata` (só campos de texto): vai como multipart.
    #[serde(default)]
    pub form: Option<Vec<(String, String)>>,
}

/// Resposta entregue ao callback de `pm.sendRequest`.
#[derive(Debug, Clone, Serialize)]
pub struct HttpReply {
    pub code: u16,
    pub status: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub time: u64,
    pub size: usize,
}

pub type HttpFn<'a> = &'a (dyn Fn(&HttpCall) -> Result<HttpReply, String> + Sync);

/// O que o script pode usar de fora: a pasta do workspace (pacotes do
/// `pm.require`) e a rede (`pm.sendRequest`).
#[derive(Default, Clone, Copy)]
pub struct Host<'a> {
    pub root: Option<&'a Path>,
    pub http: Option<HttpFn<'a>>,
}

/// Limite de `pm.sendRequest` por script (evita laço sem fim de requisições).
const MAX_SEND_REQUESTS: usize = 50;

pub fn run(code: &str, input: &ScriptInput) -> Result<ScriptOutput, Error> {
    run_with(code, input, &Host::default())
}

pub fn run_with(code: &str, input: &ScriptInput, host: &Host) -> Result<ScriptOutput, Error> {
    use rquickjs::{Context, Function, Runtime};

    let rt = Runtime::new().map_err(js_err)?;
    rt.set_memory_limit(MEMORY_LIMIT);
    rt.set_max_stack_size(1024 * 1024);
    let deadline = Rc::new(Cell::new(Instant::now() + TIME_LIMIT));
    let d = deadline.clone();
    rt.set_interrupt_handler(Some(Box::new(move || Instant::now() > d.get())));
    let ctx = Context::full(&rt).map_err(js_err)?;

    let packages = host
        .root
        .map(|r| load_packages(&r.join(PACKAGES_DIR), code))
        .unwrap_or_default();
    let mut all_code = code.to_string();
    for src in packages.values() {
        all_code.push_str(src);
    }

    let input_json = to_json(input)?;
    let code_json = to_json(&code)?;
    let packages_json = to_json(&packages)?;

    let timed_out = || Instant::now() > deadline.get();
    let call = |name: &str, arg: Option<String>| -> Result<Option<String>, Error> {
        ctx.with(|ctx| {
            let f: Function = ctx
                .globals()
                .get(name)
                .map_err(|e| fail(&ctx, e, timed_out()))?;
            match arg {
                Some(a) => f.call::<_, Option<String>>((a,)),
                None => f.call::<_, Option<String>>(()),
            }
            .map_err(|e| fail(&ctx, e, timed_out()))
        })
        .map_err(Error::Script)
    };
    // Continuações de promessas (await, then): roda até a fila esvaziar.
    let drain = || ctx.with(|ctx| while ctx.drain_jobs().is_err() && !timed_out() {});

    ctx.with(|ctx| -> Result<(), String> {
        ctx.eval::<(), _>(PRELUDE)
            .map_err(|e| fail(&ctx, e, timed_out()))?;
        for lib in LIBS.iter().filter(|l| (l.used)(&all_code)) {
            let wrapped = format!(
                "__libs[{:?}] = function (module, exports, require) {{\n{}\n}};",
                lib.name, lib.source
            );
            ctx.eval::<(), _>(wrapped)
                .map_err(|e| fail(&ctx, e, timed_out()))?;
        }
        ctx.eval::<(), _>(format!(
            "__run({input_json}, {code_json}, {packages_json});"
        ))
        .map_err(|e| fail(&ctx, e, timed_out()))
    })
    .map_err(Error::Script)?;

    // pm.sendRequest: o prelúdio enfileira; aqui sai a requisição e o callback roda.
    let mut sent = 0;
    loop {
        drain();
        let Some(spec) = call("__next", None)? else {
            break;
        };
        sent += 1;
        let reply = match (host.http, serde_json::from_str::<HttpCall>(&spec)) {
            _ if sent > MAX_SEND_REQUESTS => Err(format!(
                "mais de {MAX_SEND_REQUESTS} pm.sendRequest num só script"
            )),
            (None, _) => Err("pm.sendRequest sem rede aqui".to_string()),
            (_, Err(e)) => Err(format!("requisição inválida: {e}")),
            (Some(http), Ok(c)) => {
                // O tempo esperando a rede não conta no limite do script.
                let left = deadline.get().saturating_duration_since(Instant::now());
                let r = http(&c);
                deadline.set(Instant::now() + left);
                r
            }
        };
        let reply = match reply {
            Ok(r) => serde_json::to_string(&r).map_err(|e| Error::Script(e.to_string()))?,
            Err(e) => serde_json::json!({ "error": e }).to_string(),
        };
        call("__deliver", Some(reply))?;
    }
    drain();
    let text = call("__finish", None)?.unwrap_or_default();
    serde_json::from_str(&text).map_err(|e| Error::Script(format!("saída inválida: {e}")))
}

fn to_json<T: Serialize + ?Sized>(v: &T) -> Result<String, Error> {
    serde_json::to_string(v).map_err(|e| Error::Script(e.to_string()))
}

/// Mensagem do erro do QuickJS: a exceção do script, ou o aviso de tempo esgotado.
fn fail(ctx: &rquickjs::Ctx<'_>, e: rquickjs::Error, timed_out: bool) -> String {
    if timed_out {
        format!(
            "o script passou de {} s e foi interrompido",
            TIME_LIMIT.as_secs()
        )
    } else {
        let caught = ctx.catch();
        caught
            .as_exception()
            .and_then(|ex| ex.message())
            .unwrap_or_else(|| e.to_string())
    }
}

fn js_err(e: rquickjs::Error) -> Error {
    Error::Script(e.to_string())
}

// ---------- pacotes do Postman (pm.require) ----------

/// Nome do pacote sem o escopo do time: `@time/nome` → `nome`.
pub fn package_name(name: &str) -> &str {
    let name = name.trim();
    match name.strip_prefix('@') {
        Some(rest) => rest.split_once('/').map_or(name, |(_, n)| n),
        None => name,
    }
}

/// Arquivo do pacote dentro de `packages/`: o nome, só com caracteres seguros.
pub fn package_file(name: &str) -> String {
    let safe: String = package_name(name)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{}.js", safe.trim_start_matches('.'))
}

/// Caminho do pacote no workspace.
pub fn package_path(root: &Path, name: &str) -> PathBuf {
    root.join(PACKAGES_DIR).join(package_file(name))
}

/// Nomes em `pm.require("...")` no código (literais), na ordem, sem repetir.
pub fn required_packages(code: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = code;
    while let Some(i) = rest.find("pm.require(") {
        rest = &rest[i + "pm.require(".len()..];
        let t = rest.trim_start();
        let Some(q) = t.chars().next().filter(|c| matches!(c, '"' | '\'' | '`')) else {
            continue;
        };
        if let Some(end) = t[1..].find(q) {
            let name = t[1..1 + end].to_string();
            let builtin = name.starts_with("npm:") || name.starts_with("jsr:");
            if !builtin && !name.is_empty() && !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

/// Lê os pacotes que o código pede (e os que eles pedem), pelo nome sem escopo.
fn load_packages(dir: &Path, code: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut todo = required_packages(code);
    while let Some(name) = todo.pop() {
        let key = package_name(&name).to_string();
        if out.contains_key(&key) {
            continue;
        }
        if let Ok(src) = std::fs::read_to_string(dir.join(package_file(&name))) {
            todo.extend(required_packages(&src));
            out.insert(key, src);
        }
    }
    out
}

// ---------- rede para pm.sendRequest ----------

/// Faz a requisição numa thread com runtime próprio: o script é síncrono e
/// pode estar rodando dentro de outro runtime do tokio.
pub fn send_blocking(client: reqwest::Client, call: &HttpCall) -> Result<HttpReply, String> {
    std::thread::scope(|s| {
        s.spawn(|| {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?;
            rt.block_on(send_async(&client, call))
        })
        .join()
        .unwrap_or_else(|_| Err("a requisição falhou".into()))
    })
}

async fn send_async(client: &reqwest::Client, call: &HttpCall) -> Result<HttpReply, String> {
    let method = reqwest::Method::from_bytes(call.method.trim().to_uppercase().as_bytes())
        .map_err(|_| format!("método inválido: {}", call.method))?;
    let url = reqwest::Url::parse(call.url.trim())
        .map_err(|e| format!("URL inválida ({}): {e}", call.url))?;
    let mut b = client.request(method, url);
    for (k, v) in &call.headers {
        b = b.header(k.as_str(), v.as_str());
    }
    if let Some(form) = &call.form {
        let mut f = reqwest::multipart::Form::new();
        for (k, v) in form {
            f = f.text(k.clone(), v.clone());
        }
        b = b.multipart(f);
    } else if let Some(body) = &call.body {
        b = b.body(body.clone());
    }
    let start = Instant::now();
    let res = b.send().await.map_err(|e| e.to_string())?;
    let status = res.status();
    let headers = res
        .headers()
        .iter()
        .map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into()))
        .collect();
    let bytes = res.bytes().await.map_err(|e| e.to_string())?;
    Ok(HttpReply {
        code: status.as_u16(),
        status: status.canonical_reason().unwrap_or("").to_string(),
        headers,
        size: bytes.len(),
        body: String::from_utf8_lossy(&bytes).into_owned(),
        time: start.elapsed().as_millis() as u64,
    })
}

/// `pm.sendRequest` com um cliente HTTP padrão (sem a configuração de rede do workspace).
pub fn default_http(call: &HttpCall) -> Result<HttpReply, String> {
    send_blocking(crate::http::client(), call)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Header;

    fn request() -> ScriptRequest {
        ScriptRequest {
            method: "POST".into(),
            url: "http://x/users".into(),
            headers: IndexMap::from([("Accept".to_string(), "*/*".to_string())]),
            body: Some(r#"{"a":1}"#.into()),
        }
    }

    fn response(status: u16, body: &str) -> Response {
        Response {
            status,
            status_text: "Created".into(),
            headers: vec![Header {
                name: "content-type".into(),
                value: "application/json".into(),
            }],
            body: body.into(),
            size: body.len(),
            elapsed_ms: 12,
            body_base64: None,
        }
    }

    fn post(code: &str, res: &Response) -> ScriptOutput {
        let req = request();
        let env = HashMap::from([("base".to_string(), "http://x".to_string())]);
        let vars = HashMap::new();
        run(
            code,
            &ScriptInput {
                phase: Phase::Post,
                request_name: "Criar",
                request: &req,
                response: Some(res),
                env: &env,
                env_name: Some("dev"),
                vars: &vars,
            },
        )
        .unwrap()
    }

    fn pre(code: &str) -> ScriptOutput {
        let req = request();
        let empty = HashMap::new();
        run(
            code,
            &ScriptInput {
                phase: Phase::Pre,
                request_name: "Criar",
                request: &req,
                response: None,
                env: &empty,
                env_name: None,
                vars: &empty,
            },
        )
        .unwrap()
    }

    #[test]
    fn exemplo_da_proposta() {
        let out = post(
            r#"expect(res.status).toBe(201);
               env.set("user_id", res.json().id);"#,
            &response(201, r#"{"id": 42}"#),
        );
        assert_eq!(out.error, None);
        assert_eq!(out.tests.len(), 1);
        assert!(out.tests[0].passed);
        assert_eq!(out.env["user_id"], Some("42".into()));
    }

    #[test]
    fn falhas_dentro_e_fora_de_test() {
        let out = post(
            r#"expect(res.status).toBe(200);
               test("tem id", () => { expect(res.json()).toHaveProperty("id"); });
               test("nome certo", () => { expect(res.json().name).toBe("Ana"); });
               expect(res.json()).not.toHaveProperty("x");"#,
            &response(201, r#"{"id": 1, "name": "Bia"}"#),
        );
        let summary: Vec<_> = out
            .tests
            .iter()
            .map(|t| (t.name.as_str(), t.passed))
            .collect();
        assert_eq!(
            summary,
            [
                ("201 ser 200", false),
                ("tem id", true),
                ("nome certo", false),
                ("{\"id\":1,\"name\":\"Bia\"} não ter a propriedade x", true)
            ]
        );
        assert_eq!(
            out.tests[2].error.as_deref(),
            Some("esperado \"Bia\" ser \"Ana\"")
        );
    }

    #[test]
    fn pre_script_muda_a_requisicao() {
        let out = pre(r#"req.setHeader("authorization", "Bearer " + btoa("u:p"));
               req.url = req.url + "?x=1";
               vars.set("ts", 123);
               console.log("pronto", {a: 1});"#);
        assert_eq!(out.request.url, "http://x/users?x=1");
        assert_eq!(out.request.headers["authorization"], "Bearer dTpw");
        assert_eq!(out.vars["ts"], Some("123".into()));
        assert_eq!(out.logs, ["pronto {\"a\":1}"]);
    }

    #[test]
    fn compatibilidade_pm() {
        let out = post(
            r#"pm.test("status 201", function () { pm.response.to.have.status(201); });
               pm.test("corpo", () => {
                 const j = pm.response.json();
                 pm.expect(j.items).to.be.an("array").that.has.lengthOf(2);
                 pm.expect(j.items).to.include(2);
                 pm.expect(j).to.have.property("ok", true);
                 pm.expect(pm.response.responseTime).to.be.below(1000);
               });
               pm.test("falha", () => pm.expect(1).to.eql(2));
               pm.environment.set("token", pm.response.json().token);
               pm.collectionVariables.set("n", 1);
               pm.expect(pm.environment.get("base")).to.equal("http://x");"#,
            &response(201, r#"{"items":[1,2],"ok":true,"token":"t0k"}"#),
        );
        assert_eq!(out.error, None);
        let summary: Vec<_> = out
            .tests
            .iter()
            .map(|t| (t.name.as_str(), t.passed))
            .collect();
        assert_eq!(
            summary,
            [
                ("status 201", true),
                ("corpo", true),
                ("falha", false),
                ("\"http://x\" ser \"http://x\"", true)
            ]
        );
        assert_eq!(out.env["token"], Some("t0k".into()));
        assert_eq!(out.vars["n"], Some("1".into()));
    }

    #[test]
    fn erro_de_execucao_e_de_sintaxe() {
        let out = post("expect(1).toBe(1); naoExiste();", &response(200, "{}"));
        assert_eq!(out.tests.len(), 1, "o que rodou antes do erro conta");
        assert!(out.error.unwrap().contains("naoExiste"));

        let out = pre("if (");
        assert!(out.error.unwrap().starts_with("SyntaxError"));
    }

    #[test]
    fn sem_disco_nem_rede() {
        let out = pre(r#"console.log(typeof fetch, typeof std, typeof os);
               try { require("fs"); } catch (e) { console.log("sem fs"); }
               pm.sendRequest("http://x", (err, r) => console.log(err.message, r));"#);
        assert_eq!(
            out.logs,
            [
                "undefined undefined undefined",
                "sem fs",
                "pm.sendRequest sem rede aqui null"
            ]
        );
    }

    #[test]
    fn globais_antigos_do_postman() {
        let out = post(
            r#"tests["status 201"] = responseCode.code === 201;
               tests["nome"] = JSON.parse(responseBody).name === "Ana";
               tests["header"] = responseHeaders["content-type"] === "application/json";
               tests["tempo"] = responseTime < 1000;
               postman.setEnvironmentVariable("tok", "abc");
               postman.setGlobalVariable("g", 1);
               console.log(postman.getEnvironmentVariable("base"), environment.base, request.method, responseCode.name);
               postman.clearEnvironmentVariable("base");
               const data = 1; let request2 = request;"#,
            &response(201, r#"{"name": "Bia"}"#),
        );
        assert_eq!(out.error, None);
        let summary: Vec<_> = out
            .tests
            .iter()
            .map(|t| (t.name.as_str(), t.passed))
            .collect();
        assert_eq!(
            summary,
            [
                ("status 201", true),
                ("nome", false),
                ("header", true),
                ("tempo", true)
            ]
        );
        assert_eq!(out.env["tok"], Some("abc".into()));
        assert_eq!(out.env["base"], None);
        assert_eq!(out.vars["g"], Some("1".into()));
        assert_eq!(out.logs, ["http://x http://x POST Created"]);
    }

    #[test]
    fn scripts_podem_redeclarar_os_globais() {
        let out = post(
            "const res = pm.response.json(); let tests = 1; var req = 2; pm.environment.set('id', res.id);",
            &response(200, r#"{"id": 7}"#),
        );
        assert_eq!(out.error, None);
        assert_eq!(out.env["id"], Some("7".into()));
    }

    #[test]
    fn request_do_postman() {
        let mut req = request();
        req.url = "{{base}}/api/v1/users?page=2&q=a%20b".into();
        let empty = HashMap::new();
        let out = run(
            r#"const u = pm.request.url;
               console.log(u.getPath(), u.getQueryString(), u.query.get("q"), u.getHost());
               u.query.upsert({key: "page", value: "3"});
               pm.request.headers.upsert({key: "X-Id", value: "1"});
               pm.execution.skipRequest();"#,
            &ScriptInput {
                phase: Phase::Pre,
                request_name: "R",
                request: &req,
                response: None,
                env: &empty,
                env_name: None,
                vars: &empty,
            },
        )
        .unwrap();
        assert_eq!(out.error, None);
        assert_eq!(out.logs, ["/api/v1/users page=2&q=a%20b a b {{base}}"]);
        assert_eq!(out.request.url, "{{base}}/api/v1/users?page=3&q=a%20b");
        assert_eq!(out.request.headers["X-Id"], "1");
        assert!(out.skip);
    }

    /// Servidor HTTP de teste: responde em JSON a linha, o corpo e o Authorization pedidos.
    fn echo_server() -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut s = stream.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                loop {
                    let n = s.read(&mut chunk).unwrap_or(0);
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf).into_owned();
                    let done = text.find("\r\n\r\n").is_some_and(|end| {
                        let len = text[..end]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .and_then(|v| v.trim().parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        buf.len() >= end + 4 + len
                    });
                    if done || n == 0 {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&buf).into_owned();
                let first = text.lines().next().unwrap_or_default().to_string();
                let body = text.split("\r\n\r\n").nth(1).unwrap_or_default();
                let auth = text
                    .lines()
                    .find_map(|l| l.strip_prefix("authorization: "))
                    .unwrap_or_default();
                let reply =
                    serde_json::json!({"line": first, "body": body, "auth": auth}).to_string();
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nX-Eco: sim\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    reply.len(),
                    reply
                );
            }
        });
        format!("http://{addr}")
    }

    fn pre_with(code: &str, env: &HashMap<String, String>, root: Option<&Path>) -> ScriptOutput {
        let req = request();
        let empty = HashMap::new();
        run_with(
            code,
            &ScriptInput {
                phase: Phase::Pre,
                request_name: "Criar",
                request: &req,
                response: None,
                env,
                env_name: Some("dev"),
                vars: &empty,
            },
            &Host {
                root,
                http: Some(&default_http),
            },
        )
        .unwrap()
    }

    #[test]
    fn send_request_de_verdade() {
        let base = echo_server();
        let env = HashMap::from([("base".to_string(), base)]);
        let out = pre_with(
            r#"pm.sendRequest({
                 url: "{{base}}/login",
                 method: "POST",
                 header: [{key: "Authorization", value: "Basic x"}],
                 body: {mode: "urlencoded", urlencoded: [{key: "u", value: "a b"}]}
               }, function (err, res) {
                 pm.test("login", () => pm.expect(res.code).to.equal(200));
                 pm.environment.set("linha", res.json().line);
                 pm.environment.set("corpo", res.json().body);
                 pm.environment.set("auth", res.json().auth);
                 pm.environment.set("eco", res.headers.get("x-eco"));
                 pm.sendRequest(pm.environment.get("base") + "/2", (e, r2) => {
                   pm.collectionVariables.set("segunda", r2.json().line);
                 });
               });
               pm.environment.set("antes", "1");"#,
            &env,
            None,
        );
        assert_eq!(out.error, None);
        assert_eq!(out.tests.len(), 1);
        assert!(out.tests[0].passed);
        assert_eq!(out.env["linha"], Some("POST /login HTTP/1.1".into()));
        assert_eq!(out.env["corpo"], Some("u=a%20b".into()));
        assert_eq!(out.env["auth"], Some("Basic x".into()));
        assert_eq!(out.env["eco"], Some("sim".into()));
        assert_eq!(out.env["antes"], Some("1".into()));
        assert_eq!(out.vars["segunda"], Some("GET /2 HTTP/1.1".into()));
    }

    #[test]
    fn send_request_com_await_e_erro() {
        let base = echo_server();
        let env = HashMap::from([("base".to_string(), base)]);
        let out = pre_with(
            r#"const r = await pm.sendRequest(pm.environment.get("base") + "/a");
               pm.environment.set("ok", r.json().line);
               try { await pm.sendRequest("http://127.0.0.1:1/x"); } catch (e) { pm.environment.set("falhou", "sim"); }"#,
            &env,
            None,
        );
        assert_eq!(out.error, None);
        assert_eq!(out.env["ok"], Some("GET /a HTTP/1.1".into()));
        assert_eq!(out.env["falhou"], Some("sim".into()));
    }

    #[test]
    fn pm_require_de_pacote() {
        let base = echo_server();
        let dir = crate::testutil::tempdir("pkg");
        std::fs::create_dir_all(dir.join(PACKAGES_DIR)).unwrap();
        std::fs::write(
            package_path(&dir, "autenticar-plugin"),
            r#"const util = pm.require("util-x");
               function autenticar(cb) {
                 pm.sendRequest(pm.environment.get("base") + pm.request.url.getPath(), (err, res) => {
                   pm.environment.set("token", util.prefixo + res.json().line);
                   if (cb) cb();
                 });
               }
               module.exports = { autenticar };"#,
        )
        .unwrap();
        std::fs::write(package_path(&dir, "util-x"), "exports.prefixo = 'T:';").unwrap();
        let env = HashMap::from([("base".to_string(), base)]);
        let out = pre_with(
            r#"const { autenticar } = pm.require('@meu-time/autenticar-plugin');
               autenticar(() => console.log("autenticado"));
               try { pm.require("nao-existe"); } catch (e) { console.log(e.message); }"#,
            &env,
            Some(&dir),
        );
        assert_eq!(out.error, None);
        assert_eq!(out.env["token"], Some("T:GET /users HTTP/1.1".into()));
        assert_eq!(
            out.logs,
            [
                "pacote \"nao-existe\" não encontrado: coloque o código em packages/nao-existe.js no workspace",
                "autenticado"
            ]
        );
        assert_eq!(package_file("@time/a b"), "a_b.js");
        assert_eq!(
            required_packages("pm.require('@t/x'); pm.require( \"y\" ); pm.require('npm:lodash')"),
            ["@t/x", "y"]
        );
    }

    #[test]
    fn bibliotecas_embutidas() {
        let out = pre(r#"
            const C = require("crypto-js");
            console.log(CryptoJS.HmacSHA256("The quick brown fox jumps over the lazy dog", "key").toString());
            console.log(C.MD5("abc").toString(), C.SHA1("abc").toString(CryptoJS.enc.Hex));
            console.log(CryptoJS.enc.Base64.stringify(CryptoJS.enc.Utf8.parse("olá")));
            const id = require("uuid").v4();
            console.log(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(id));
            console.log(_.get({a: {b: [1, 2]}}, "a.b[1]"), require("lodash").chunk([1,2,3], 2).length);
            const moment = require("moment");
            console.log(moment.utc("2024-01-31T10:00:00Z").add(1, "day").format("YYYY-MM-DD HH:mm"));
            console.log(atob(btoa("raven")), require("btoa")("a"));
            console.log(JSON.stringify(xml2Json('<?xml version="1.0"?><r a="1"><i>x</i><i>y &amp; z</i><v/></r>')));
        "#);
        assert_eq!(out.error, None);
        assert_eq!(
            out.logs,
            [
                "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8",
                "900150983cd24fb0d6963f7d28e17f72 a9993e364706816aba3e25717850c26c9cd0d89d",
                "b2zDoQ==",
                "true",
                "2 2",
                "2024-02-01 10:00",
                "raven YQ==",
                r#"{"r":{"i":["x","y & z"],"v":"","$":{"a":"1"}}}"#
            ]
        );
    }

    #[test]
    fn laco_infinito_e_interrompido() {
        let req = request();
        let empty = HashMap::new();
        let start = Instant::now();
        let err = run(
            "while (true) {}",
            &ScriptInput {
                phase: Phase::Pre,
                request_name: "",
                request: &req,
                response: None,
                env: &empty,
                env_name: None,
                vars: &empty,
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("interrompido"), "{err}");
        assert!(start.elapsed() < Duration::from_secs(8));
    }
}
