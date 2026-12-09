//! Sugestões para o assistente, calculadas sem IA (como as rotinas do Spider):
//! requisições sem testes, variáveis usadas e não definidas, monitor falhando e
//! collection sem documentação. A tela monta o texto (no idioma dela) a partir do
//! `kind` e dos números, e oferece pedir ao assistente.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::workspace::Node;
use crate::{Error, Session};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Suggestion {
    /// Identifica a sugestão para "não perguntar de novo" (ex.: "no_tests", "monitor:Prod").
    pub key: String,
    /// no_tests | undefined_vars | monitor_failing | no_docs
    pub kind: &'static str,
    pub count: usize,
    /// Nomes para mostrar (requisições, variáveis ou o monitor), no máximo alguns.
    pub names: Vec<String>,
    /// Caminhos envolvidos (para o pedido ao assistente).
    pub paths: Vec<String>,
}

const SHOWN: usize = 5;

fn requests(nodes: &[Node], out: &mut Vec<(String, String)>) {
    for n in nodes {
        match n {
            Node::Folder { children, .. } => requests(children, out),
            Node::Request { name, path, .. } => out.push((name.clone(), path.clone())),
        }
    }
}

/// Nomes de `{{variáveis}}` num texto (sem as dinâmicas `{{$…}}`).
pub fn var_names(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else { break };
        let name = after[..end].trim();
        if !name.is_empty() && !name.starts_with('$') && !name.contains(char::is_whitespace) {
            out.insert(name.to_string());
        }
        rest = &after[end + 2..];
    }
    out
}

/// Variáveis criadas por scripts (`vars.set("nome", …)` ou `pm.*.set("nome", …)`).
fn script_sets(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for marker in [".set(\"", ".set('"] {
        let mut rest = text;
        while let Some(i) = rest.find(marker) {
            let after = &rest[i + marker.len()..];
            let quote = if marker.ends_with('"') { '"' } else { '\'' };
            if let Some(end) = after.find(quote) {
                out.insert(after[..end].to_string());
            }
            rest = after;
        }
    }
    out
}

impl Session {
    pub fn suggestions(&self) -> Result<Vec<Suggestion>, Error> {
        let mut list = Vec::new();
        let mut reqs = Vec::new();
        requests(&self.tree()?, &mut reqs);

        let mut no_tests = Vec::new();
        let mut no_docs = Vec::new();
        let mut used: Vec<(String, String, BTreeSet<String>)> = Vec::new();
        let mut set_by_scripts = BTreeSet::new();
        for (name, path) in &reqs {
            let Ok(req) = self.read_request(path) else {
                continue;
            };
            let post = req
                .scripts
                .as_ref()
                .and_then(|s| s.post.as_deref())
                .unwrap_or("");
            let pre = req
                .scripts
                .as_ref()
                .and_then(|s| s.pre.as_deref())
                .unwrap_or("");
            if !post.contains("test(") && !post.contains("pm.test(") {
                no_tests.push((name.clone(), path.clone()));
            }
            if req.docs.trim().is_empty() {
                no_docs.push((name.clone(), path.clone()));
            }
            set_by_scripts.extend(script_sets(pre));
            set_by_scripts.extend(script_sets(post));
            let text = serde_json::to_string(&req).unwrap_or_default();
            used.push((name.clone(), path.clone(), var_names(&text)));
        }

        if !no_tests.is_empty() {
            list.push(Suggestion {
                key: "no_tests".into(),
                kind: "no_tests",
                count: no_tests.len(),
                names: no_tests.iter().take(SHOWN).map(|r| r.0.clone()).collect(),
                paths: no_tests.iter().map(|r| r.1.clone()).collect(),
            });
        }

        // Definidas em algum lugar: camadas da requisição, qualquer ambiente ou scripts.
        let mut in_envs = BTreeSet::new();
        for env in self.environments().unwrap_or_default() {
            if let Ok(e) = self.read_environment(&env) {
                in_envs.extend(e.variables.into_iter().map(|v| v.key));
            }
        }
        let mut missing = BTreeSet::new();
        let mut missing_paths = Vec::new();
        for (_, path, names) in &used {
            if names.is_empty() {
                continue;
            }
            let known: BTreeSet<String> = self
                .variables(Some(path))
                .unwrap_or_default()
                .into_iter()
                .map(|v| v.key)
                .collect();
            let here: Vec<&String> = names
                .iter()
                .filter(|n| {
                    !known.contains(*n) && !in_envs.contains(*n) && !set_by_scripts.contains(*n)
                })
                .collect();
            if !here.is_empty() {
                missing.extend(here.into_iter().cloned());
                missing_paths.push(path.clone());
            }
        }
        if !missing.is_empty() {
            list.push(Suggestion {
                key: "undefined_vars".into(),
                kind: "undefined_vars",
                count: missing.len(),
                names: missing.into_iter().take(SHOWN).collect(),
                paths: missing_paths,
            });
        }

        for m in self.monitors().unwrap_or_default() {
            if let Some(last) = m.results.first()
                && !last.passed
            {
                list.push(Suggestion {
                    key: format!("monitor:{}:{}", m.config.name, last.ts),
                    kind: "monitor_failing",
                    count: last.failed_requests.max(1),
                    names: vec![m.config.name.clone()],
                    paths: vec![m.config.target.clone()],
                });
            }
        }

        // Só vale sugerir docs quando a maior parte está sem.
        if no_docs.len() >= 3 && no_docs.len() * 2 > reqs.len() {
            list.push(Suggestion {
                key: "no_docs".into(),
                kind: "no_docs",
                count: no_docs.len(),
                names: no_docs.iter().take(SHOWN).map(|r| r.0.clone()).collect(),
                paths: no_docs.iter().map(|r| r.1.clone()).collect(),
            });
        }
        Ok(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acha_variaveis() {
        let v = var_names("{{base_url}}/x/{{ id }}?t={{$timestamp}}&{{a b}}");
        assert_eq!(v.into_iter().collect::<Vec<_>>(), ["base_url", "id"]);
    }

    #[test]
    fn variaveis_de_script() {
        let v = script_sets("vars.set(\"token\", x); pm.environment.set('user_id', 1)");
        assert!(v.contains("token") && v.contains("user_id"));
    }
}
