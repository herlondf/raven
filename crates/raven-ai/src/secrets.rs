//! Detecção de segredos: tokens de provedores conhecidos, chaves privadas,
//! arquivos `.env` e textos de alta entropia. Usada por [`crate::redact`]
//! antes de mandar qualquer coisa a um modelo.
//!
//! Uma linha com `raven:allow` (ou `gitleaks:allow`) não é examinada.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

/// Linhas maiores que isto não são examinadas (código minificado, dados).
pub const MAX_LINE: usize = 4000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Id da regra, ex. `aws-access-key`.
    pub rule: String,
    /// Nome da regra para pessoas, ex. "Chave de acesso AWS".
    pub name: String,
    pub path: String,
    /// Linha (0 para um achado do arquivo inteiro).
    pub line: u32,
    /// A linha, com o segredo mascarado.
    pub text: String,
}

/// Um padrão do usuário.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CustomPattern {
    pub name: String,
    pub regex: String,
}

/// Quais regras rodam.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Ids das regras embutidas desligadas (também `entropy` e
    /// `sensitive-file`).
    pub disabled: Vec<String>,
    pub custom: Vec<CustomPattern>,
    /// Procurar textos longos com cara de aleatórios.
    pub entropy: bool,
    /// Tratar como sensíveis arquivos `.env`, de chave e afins.
    pub sensitive_files: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            disabled: Vec::new(),
            custom: Vec::new(),
            entropy: true,
            sensitive_files: true,
        }
    }
}

#[derive(Clone, Copy)]
enum Check {
    /// O trecho encontrado é o segredo.
    None,
    /// O valor não pode parecer um exemplo e precisa ser variado o bastante.
    Value,
}

struct Rule {
    id: String,
    name: String,
    re: Regex,
    /// Textos em minúsculas; a linha precisa ter um deles (filtro rápido).
    keywords: Vec<&'static str>,
    check: Check,
}

/// Regras embutidas: (id, nome, palavras-chave, regex, conferência). O
/// segredo é o primeiro grupo de captura, ou o trecho inteiro.
#[rustfmt::skip]
const BUILTIN: &[(&str, &str, &[&str], &str, Check)] = &[
    ("aws-access-key", "Chave de acesso AWS", &["akia", "asia", "abia", "acca"],
        r"\b((?:AKIA|ASIA|ABIA|ACCA)[0-9A-Z]{16})\b", Check::None),
    ("aws-secret-key", "Chave secreta AWS", &["aws"],
        r#"(?i)aws.{0,20}?secret.{0,20}?["'\s:=]+([A-Za-z0-9/+=]{40})(?:[^A-Za-z0-9/+=]|$)"#, Check::Value),
    ("github-token", "Token do GitHub", &["ghp_", "gho_", "ghu_", "ghs_", "ghr_"],
        r"\b((?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{36,255})\b", Check::None),
    ("github-pat", "Token granular do GitHub", &["github_pat_"],
        r"\b(github_pat_[A-Za-z0-9_]{60,255})\b", Check::None),
    ("gitlab-token", "Token do GitLab", &["glpat-", "gldt-", "glrt-", "glptt-", "glsoat-"],
        r"\b((?:glpat|gldt|glrt|glptt|glsoat)-[A-Za-z0-9_\-]{20,})", Check::None),
    ("slack-token", "Token do Slack", &["xox"],
        r"\b(xox[abposr]-[A-Za-z0-9-]{10,})", Check::None),
    ("slack-webhook", "Webhook do Slack", &["hooks.slack.com"],
        r"(https://hooks\.slack\.com/(?:services|workflows)/[A-Za-z0-9+/_-]{20,})", Check::None),
    ("stripe-key", "Chave da Stripe", &["sk_live_", "rk_live_", "sk_test_", "rk_test_"],
        r"\b((?:sk|rk)_(?:live|test)_[A-Za-z0-9]{16,})\b", Check::None),
    ("google-api-key", "Chave de API do Google", &["aiza"],
        r"\b(AIza[0-9A-Za-z_\-]{35})(?:[^0-9A-Za-z_\-]|$)", Check::None),
    ("google-oauth-secret", "Segredo de cliente OAuth do Google", &["gocspx-"],
        r"\b(GOCSPX-[A-Za-z0-9_\-]{28})", Check::None),
    ("openai-key", "Chave de API da OpenAI", &["sk-", "t3blbkfj"],
        r"\b(sk-(?:(?:proj|svcacct|admin)-[A-Za-z0-9_\-]{40,}|[A-Za-z0-9]{20}T3BlbkFJ[A-Za-z0-9]{20}))", Check::None),
    ("anthropic-key", "Chave de API da Anthropic", &["sk-ant-"],
        r"\b(sk-ant-(?:api|admin)\d{2}-[A-Za-z0-9_\-]{80,})", Check::None),
    ("private-key", "Chave privada", &["private key"],
        r"(-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY(?: BLOCK)?-----)", Check::None),
    ("jwt", "JSON Web Token", &["eyj"],
        r"\b(eyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,})", Check::None),
    ("npm-token", "Token do npm", &["npm_"],
        r"\b(npm_[A-Za-z0-9]{36})\b", Check::None),
    ("pypi-token", "Token do PyPI", &["pypi-"],
        r"\b(pypi-AgEIcHlwaS5vcmc[A-Za-z0-9_\-]{50,})", Check::None),
    ("sendgrid-key", "Chave do SendGrid", &["sg."],
        r"\b(SG\.[A-Za-z0-9_\-]{22}\.[A-Za-z0-9_\-]{43})\b", Check::None),
    ("huggingface-token", "Token do Hugging Face", &["hf_"],
        r"\b(hf_[A-Za-z0-9]{34,})\b", Check::None),
    ("digitalocean-token", "Token da DigitalOcean", &["dop_v1_", "doo_v1_"],
        r"\b((?:dop|doo)_v1_[a-f0-9]{64})\b", Check::None),
    ("azure-storage-key", "Chave de armazenamento do Azure", &["accountkey="],
        r"(?i)AccountKey=([A-Za-z0-9+/=]{86,88})", Check::None),
    ("url-password", "Senha numa URL", &["://"],
        r"\b[a-zA-Z][a-zA-Z0-9+.\-]{1,20}://[^/\s:@'\x22]{1,64}:([^/\s:@'\x22]{3,128})@[A-Za-z0-9.\-]+", Check::Value),
    ("secret-assignment", "Segredo escrito no código", &["secret", "token", "passw", "pwd", "api_key", "apikey", "api-key", "access_key", "auth_key"],
        r#"(?i)(?:secret|token|passw(?:or)?d|pwd|api[_\-]?key|access[_\-]?key|auth[_\-]?key)[a-z0-9_.\-]*["']?\s*(?::|=|:=|=>)\s*["']([^"'\s]{8,})["']"#, Check::Value),
];

static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    BUILTIN
        .iter()
        .map(|(id, name, keywords, re, check)| Rule {
            id: (*id).to_owned(),
            name: (*name).to_owned(),
            re: Regex::new(re).expect("regra de segredo embutida"),
            keywords: keywords.to_vec(),
            check: *check,
        })
        .collect()
});

/// Ids e nomes das regras embutidas.
pub fn builtin_rules() -> Vec<(&'static str, &'static str)> {
    BUILTIN.iter().map(|r| (r.0, r.1)).collect()
}

static ENTROPY_TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    // Entre aspas, ou o valor de `chave = …` / `chave: …` (não `caminho::nome`).
    Regex::new(r#"(?:["'`]|[^:=!<>]=\s*|[^:]:\s+)([A-Za-z0-9+/_\-]{32,}={0,2})(?:["'`\s),;]|$)"#)
        .unwrap()
});

/// Entropia de Shannon em bits por caractere.
pub fn entropy(s: &str) -> f64 {
    let mut counts = [0u32; 256];
    let mut n = 0u32;
    for b in s.bytes() {
        counts[b as usize] += 1;
        n += 1;
    }
    if n == 0 {
        return 0.0;
    }
    counts
        .iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = f64::from(c) / f64::from(n);
            -p * p.log2()
        })
        .sum()
}

/// Se um valor parece um exemplo, e não um segredo de verdade.
fn placeholder(v: &str) -> bool {
    let l = v.to_lowercase();
    const WORDS: &[&str] = &[
        "example",
        "changeme",
        "change_me",
        "placeholder",
        "your",
        "dummy",
        "sample",
        "redacted",
        "xxxx",
        "****",
        "....",
        "password",
        "secret",
        "token",
        "foobar",
        "<",
        ">",
        "${",
        "{{",
        "%s",
        "%(",
        "$(",
        "env(",
        "process.env",
        "getenv",
        "none",
        "null",
        "undefined",
        "todo",
    ];
    WORDS.iter().any(|w| l.contains(w))
}

/// Se um valor é variado o bastante para ser senha ou chave (não palavra ou nome).
fn varied(v: &str) -> bool {
    let classes = [
        v.chars().any(|c| c.is_ascii_lowercase()),
        v.chars().any(|c| c.is_ascii_uppercase()),
        v.chars().any(|c| c.is_ascii_digit()),
        v.chars().any(|c| !c.is_ascii_alphanumeric()),
    ];
    classes.iter().filter(|c| **c).count() >= 2 && entropy(v) >= 3.0
}

/// Um token com cara de aleatório: maiúsculas, minúsculas e dígitos, alta
/// entropia, e não é um hash.
fn random_token(t: &str) -> bool {
    let t = t.trim_end_matches('=');
    if t.len() < 32 {
        return false;
    }
    let hex = t.chars().all(|c| c.is_ascii_hexdigit());
    let upper = t.chars().filter(|c| c.is_ascii_uppercase()).count();
    let lower = t.chars().filter(|c| c.is_ascii_lowercase()).count();
    let digits = t.chars().filter(|c| c.is_ascii_digit()).count();
    // Palavras ligadas por separadores (identificadores, caminhos, slugs).
    let longest_word = t
        .split(|c: char| !c.is_ascii_alphabetic())
        .map(str::len)
        .max()
        .unwrap_or(0);
    // Texto aleatório troca entre minúscula, maiúscula e dígito umas duas
    // vezes em três; nomes CamelCase e caminhos, bem menos.
    let class = |c: char| match c {
        'a'..='z' => 0,
        'A'..='Z' => 1,
        '0'..='9' => 2,
        _ => 3,
    };
    let chars: Vec<char> = t.chars().collect();
    let switches = chars
        .windows(2)
        .filter(|w| class(w[0]) != class(w[1]))
        .count();
    let rate = switches as f64 / (chars.len() - 1) as f64;
    let integrity = ["sha256-", "sha384-", "sha512-"]
        .iter()
        .any(|p| t.starts_with(p));
    !hex && !integrity
        && t.matches('_').count() < 3
        && upper >= 3
        && lower >= 3
        && digits >= 2
        && longest_word < 16
        && rate >= 0.45
        && entropy(t) >= 4.5
}

/// Arquivos sensíveis seja qual for o conteúdo (`.env`, chaves privadas).
pub fn sensitive_file(path: &str) -> Option<&'static str> {
    let name = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_lowercase();
    if name == ".env" || (name.starts_with(".env.") && !example_env(&name)) {
        return Some("Arquivo de ambiente");
    }
    if matches!(
        name.as_str(),
        "id_rsa" | "id_dsa" | "id_ecdsa" | "id_ed25519" | ".git-credentials" | ".netrc" | ".pgpass"
    ) {
        return Some("Arquivo de credenciais");
    }
    let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    if matches!(
        ext,
        "pem" | "key" | "p12" | "pfx" | "jks" | "keystore" | "ppk"
    ) {
        return Some("Arquivo de chave");
    }
    None
}

fn example_env(name: &str) -> bool {
    ["example", "sample", "template", "dist", "defaults", "test"]
        .iter()
        .any(|w| name.ends_with(w))
}

/// Arquivos onde não vale procurar textos aleatórios (hashes e dados gerados).
fn skip_entropy(path: &str) -> bool {
    let name = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_lowercase();
    name.ends_with(".lock")
        || name.ends_with("-lock.json")
        || name.ends_with("lock.yaml")
        || name == "go.sum"
        || name.ends_with(".min.js")
        || name.ends_with(".min.css")
        || name.ends_with(".map")
        || name.ends_with(".svg")
        || name.ends_with(".snap")
}

/// Mascara o meio de `secret` em `line`.
fn mask(line: &str, secret: &str) -> String {
    let n = secret.chars().count();
    let masked = if n <= 8 {
        "•".repeat(n)
    } else {
        let head: String = secret.chars().take(4).collect();
        let tail: String = secret.chars().skip(n - 2).collect();
        format!("{head}{}{tail}", "•".repeat((n - 6).min(16)))
    };
    let text = line.replace(secret, &masked);
    let text = text.trim();
    if text.chars().count() > 160 {
        format!("{}…", text.chars().take(159).collect::<String>())
    } else {
        text.to_owned()
    }
}

pub struct Scanner {
    custom: Vec<Rule>,
    disabled: HashSet<String>,
    entropy: bool,
    sensitive_files: bool,
}

impl Default for Scanner {
    /// Todas as regras embutidas, sem padrões do usuário.
    fn default() -> Self {
        Self::new(&Config::default()).0
    }
}

impl Scanner {
    /// Um examinador para `config`; padrões inválidos são informados e
    /// pulados.
    pub fn new(config: &Config) -> (Self, Vec<String>) {
        let mut errors = Vec::new();
        let mut custom = Vec::new();
        for (i, p) in config.custom.iter().enumerate() {
            if p.regex.trim().is_empty() {
                continue;
            }
            match Regex::new(&p.regex) {
                Ok(re) => custom.push(Rule {
                    id: format!("custom-{}", i + 1),
                    name: if p.name.trim().is_empty() {
                        p.regex.clone()
                    } else {
                        p.name.clone()
                    },
                    re,
                    keywords: Vec::new(),
                    check: Check::None,
                }),
                Err(e) => errors.push(format!("{}: {e}", p.regex)),
            }
        }
        let scanner = Self {
            custom,
            disabled: config.disabled.iter().cloned().collect(),
            entropy: config.entropy,
            sensitive_files: config.sensitive_files,
        };
        (scanner, errors)
    }

    /// Os achados de uma linha de `path`.
    pub fn scan_line(&self, path: &str, line_no: u32, line: &str) -> Vec<Finding> {
        let mut out = Vec::new();
        if line.len() > MAX_LINE || line.contains("raven:allow") || line.contains("gitleaks:allow")
        {
            return out;
        }
        let lower = line.to_lowercase();
        let mut seen: HashSet<String> = HashSet::new();
        let builtin = RULES.iter().filter(|r| !self.disabled.contains(&r.id));
        for rule in builtin.chain(&self.custom) {
            if !rule.keywords.is_empty() && !rule.keywords.iter().any(|k| lower.contains(k)) {
                continue;
            }
            for caps in rule.re.captures_iter(line) {
                let Some(m) = caps.get(1).or_else(|| caps.get(0)) else {
                    continue;
                };
                let secret = m.as_str();
                if matches!(rule.check, Check::Value) && (placeholder(secret) || !varied(secret)) {
                    continue;
                }
                if !seen.insert(secret.to_owned()) {
                    continue;
                }
                out.push(Finding {
                    rule: rule.id.clone(),
                    name: rule.name.clone(),
                    path: path.to_owned(),
                    line: line_no,
                    text: mask(line, secret),
                });
            }
        }
        if self.entropy && !self.disabled.contains("entropy") && !skip_entropy(path) {
            for caps in ENTROPY_TOKEN.captures_iter(line) {
                let t = &caps[1];
                if !random_token(t)
                    || seen.iter().any(|s| s.contains(t) || t.contains(s.as_str()))
                    || line.contains(&format!("base64,{t}"))
                {
                    continue;
                }
                seen.insert(t.to_owned());
                out.push(Finding {
                    rule: "entropy".into(),
                    name: "Texto de alta entropia".into(),
                    path: path.to_owned(),
                    line: line_no,
                    text: mask(line, t),
                });
            }
        }
        out
    }

    /// Um achado para um nome de arquivo sensível, se houver.
    pub fn scan_path(&self, path: &str) -> Option<Finding> {
        if !self.sensitive_files || self.disabled.contains("sensitive-file") {
            return None;
        }
        let name = sensitive_file(path)?;
        Some(Finding {
            rule: "sensitive-file".into(),
            name: name.into(),
            path: path.to_owned(),
            line: 0,
            text: String::new(),
        })
    }

    /// Os achados de um texto inteiro.
    pub fn scan_text(&self, path: &str, text: &str) -> Vec<Finding> {
        let mut out: Vec<Finding> = self.scan_path(path).into_iter().collect();
        for (i, line) in text.lines().enumerate() {
            out.extend(self.scan_line(path, i as u32 + 1, line));
        }
        out
    }
}

#[cfg(test)]
mod tests;
