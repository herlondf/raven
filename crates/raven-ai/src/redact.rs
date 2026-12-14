//! Mascara segredos antes de qualquer coisa ir para um modelo:
//!
//! - [`redact`]: o que o detector de [`crate::secrets`] aponta. Uma linha
//!   apontada é trocada inteira, e toda linha de um arquivo sensível
//!   (`.env`, chaves privadas) também.
//! - [`mask_values`]: valores de segredo conhecidos (as variáveis secretas
//!   do ambiente), onde quer que apareçam.
//! - [`mask_headers`]: o valor de cabeçalhos de autenticação e cookies.

use std::sync::LazyLock;

use regex::Regex;

use crate::secrets::{MAX_LINE, Scanner};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Redacted {
    pub text: String,
    /// Linhas mascaradas.
    pub masked: usize,
    /// Nomes do que foi achado, ex. "Chave de acesso AWS".
    pub kinds: Vec<String>,
}

/// Mascara os segredos de `text`. Diffs são seguidos arquivo a arquivo (um
/// `.env` dentro de um diff é mascarado); outro texto é examinado como
/// `path` (vazio quando não vem de um arquivo).
pub fn redact(scanner: &Scanner, path: &str, text: &str) -> Redacted {
    let mut out = Redacted::default();
    let mut current = path.to_owned();
    let mut sensitive = scanner.scan_path(path).map(|f| f.name);
    if let Some(name) = &sensitive {
        note(&mut out, name);
    }
    let mut kept = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let newline = &line[body.len()..];
        if let Some(p) = diff_path(body) {
            current = p.to_owned();
            sensitive = scanner.scan_path(&current).map(|f| f.name);
            if let Some(name) = &sensitive {
                note(&mut out, name);
            }
            kept.push_str(line);
            continue;
        }
        let in_diff_header = body.starts_with("diff --git ")
            || body.starts_with("--- /dev/null")
            || body.starts_with("@@")
            || body.starts_with("index ");
        if let Some(name) = sensitive
            .as_ref()
            .filter(|_| !in_diff_header && !body.is_empty())
        {
            let prefix = diff_prefix(body);
            kept.push_str(&format!("{prefix}[mascarado pelo Raven: {name}]{newline}"));
            out.masked += 1;
            continue;
        }
        if body.len() > MAX_LINE {
            // O detector não examina linhas tão longas: ficam de fora.
            let prefix = diff_prefix(body);
            kept.push_str(&format!("{prefix}[linha longa omitida]{newline}"));
            continue;
        }
        let findings = scanner.scan_line(&current, 0, body);
        if let Some(f) = findings.first() {
            let prefix = diff_prefix(body);
            kept.push_str(&format!(
                "{prefix}[segredo mascarado pelo Raven: {}]{newline}",
                f.name
            ));
            out.masked += 1;
            for f in &findings {
                note(&mut out, &f.name);
            }
            continue;
        }
        kept.push_str(line);
    }
    out.text = kept;
    out
}

fn note(out: &mut Redacted, name: &str) {
    if !out.kinds.iter().any(|k| k == name) {
        out.kinds.push(name.to_owned());
    }
}

/// O caminho de uma linha `--- a/caminho` ou `+++ b/caminho` de um diff.
fn diff_path(line: &str) -> Option<&str> {
    if let Some(p) = line.strip_prefix("--- a/") {
        return Some(p);
    }
    let p = line.strip_prefix("+++ ")?;
    if p == "/dev/null" {
        return None;
    }
    Some(p.strip_prefix("b/").unwrap_or(p))
}

/// O `+`, `-` ou espaço de uma linha de diff, mantido para o diff ainda
/// ser lido.
fn diff_prefix(line: &str) -> &str {
    match line.chars().next() {
        Some(c @ ('+' | '-' | ' ')) => &line[..c.len_utf8()],
        _ => "",
    }
}

/// Valores menores que isto não são trocados: casariam com texto comum.
const MIN_VALUE: usize = 4;

/// Troca cada valor de segredo conhecido (`(nome, valor)`, valor com pelo
/// menos 4 bytes) por `[segredo mascarado: {{nome}}]`. Os valores mais
/// longos vão primeiro, para um valor contido em outro não deixar sobras.
pub fn mask_values<N: AsRef<str>, V: AsRef<str>>(text: &str, values: &[(N, V)]) -> String {
    let mut list: Vec<(&str, &str)> = values
        .iter()
        .map(|(n, v)| (n.as_ref(), v.as_ref()))
        .filter(|(_, v)| v.len() >= MIN_VALUE)
        .collect();
    list.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    let mut out = text.to_owned();
    for (name, value) in list {
        if out.contains(value) {
            out = out.replace(value, &format!("[segredo mascarado: {{{{{name}}}}}]"));
        }
    }
    out
}

/// Cabeçalhos cujo valor é uma credencial.
const SECRET_HEADERS: &str = "authorization|proxy-authorization|cookie|set-cookie|x-api-key|x-auth-token|x-amz-security-token";

/// `Nome: valor` no começo de uma linha.
static HEADER_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?im)^([ \t]*(?:{SECRET_HEADERS})[ \t]*:[ \t]*)[^\r\n]*[^\s]"
    ))
    .expect("regex de cabeçalho")
});

/// `"nome": "valor"` em JSON.
static JSON_FIELD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r#"(?i)("(?:{SECRET_HEADERS})"\s*:\s*)"(?:[^"\\]|\\.)*""#
    ))
    .expect("regex de campo JSON")
});

/// Mascara o valor dos cabeçalhos Authorization, Proxy-Authorization,
/// Cookie, Set-Cookie, X-Api-Key, X-Auth-Token e X-Amz-Security-Token: em linhas `Nome: valor`
/// (sem diferença entre maiúsculas e minúsculas) e em campos JSON
/// `"authorization": "…"`.
pub fn mask_headers(text: &str) -> String {
    let out = HEADER_LINE.replace_all(text, "${1}[segredo mascarado]");
    JSON_FIELD
        .replace_all(&out, "${1}\"[segredo mascarado]\"")
        .into_owned()
}
