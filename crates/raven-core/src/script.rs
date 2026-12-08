//! Pré e pós-scripts em JavaScript (QuickJS). Ver PROPOSTA.md, seção 7.
//!
//! O script não tem disco nem rede: só a API do prelúdio (`req`, `res`, `env`,
//! `vars`, `expect`, `test`, `console`, `pm`). Tempo e memória são limitados.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::http::Response;

const PRELUDE: &str = include_str!("script/prelude.js");
const TIME_LIMIT: Duration = Duration::from_secs(5);
const MEMORY_LIMIT: usize = 64 * 1024 * 1024;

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
}

pub fn run(code: &str, input: &ScriptInput) -> Result<ScriptOutput, Error> {
    use rquickjs::{Context, Runtime};

    let rt = Runtime::new().map_err(js_err)?;
    rt.set_memory_limit(MEMORY_LIMIT);
    rt.set_max_stack_size(1024 * 1024);
    let deadline = Instant::now() + TIME_LIMIT;
    rt.set_interrupt_handler(Some(Box::new(move || Instant::now() > deadline)));
    let ctx = Context::full(&rt).map_err(js_err)?;

    let input_json = serde_json::to_string(input).map_err(|e| Error::Script(e.to_string()))?;
    let code_json = serde_json::to_string(code).map_err(|e| Error::Script(e.to_string()))?;
    let program = format!("{PRELUDE}\n__run({input_json}, {code_json});");

    let result: Result<String, String> = ctx.with(|ctx| {
        ctx.eval::<String, _>(program).map_err(|e| {
            if Instant::now() > deadline {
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
        })
    });
    let text = result.map_err(Error::Script)?;
    serde_json::from_str(&text).map_err(|e| Error::Script(format!("saída inválida: {e}")))
}

fn js_err(e: rquickjs::Error) -> Error {
    Error::Script(e.to_string())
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
        let out = pre(r#"console.log(typeof require, typeof fetch, typeof std, typeof os);"#);
        assert_eq!(out.logs, ["undefined undefined undefined undefined"]);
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
