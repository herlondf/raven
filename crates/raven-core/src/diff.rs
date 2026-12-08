//! Comparar respostas: status, tempo, headers e um diff por linhas do corpo.

use serde::Serialize;
use serde_json::Value;

use crate::http::Response;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    Same,
    Add,
    Del,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Line {
    pub op: Op,
    /// Número da linha em A (1...) quando existe lá.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub b: Option<usize>,
    pub text: String,
}

/// Diff por linhas (maior subsequência comum). Corta o começo e o fim
/// iguais antes; se o meio ainda for grande demais, marca tudo como trocado.
pub fn lines(a: &str, b: &str) -> Vec<Line> {
    let la: Vec<&str> = a.lines().collect();
    let lb: Vec<&str> = b.lines().collect();
    let mut pre = 0;
    while pre < la.len() && pre < lb.len() && la[pre] == lb[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < la.len() - pre
        && suf < lb.len() - pre
        && la[la.len() - 1 - suf] == lb[lb.len() - 1 - suf]
    {
        suf += 1;
    }
    let (ma, mb) = (&la[pre..la.len() - suf], &lb[pre..lb.len() - suf]);
    let mut out: Vec<Line> = (0..pre)
        .map(|i| Line {
            op: Op::Same,
            a: Some(i + 1),
            b: Some(i + 1),
            text: la[i].into(),
        })
        .collect();
    let (n, m) = (ma.len(), mb.len());
    let mut ops: Vec<Op> = Vec::with_capacity(n + m);
    if n * m <= 4_000_000 {
        // dp[i][j] = LCS de ma[i..] e mb[j..]
        let w = m + 1;
        let mut dp = vec![0u32; (n + 1) * w];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                dp[i * w + j] = if ma[i] == mb[j] {
                    dp[(i + 1) * w + j + 1] + 1
                } else {
                    dp[(i + 1) * w + j].max(dp[i * w + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n || j < m {
            if i < n && j < m && ma[i] == mb[j] {
                ops.push(Op::Same);
                i += 1;
                j += 1;
            } else if i < n && (j == m || dp[(i + 1) * w + j] >= dp[i * w + j + 1]) {
                ops.push(Op::Del);
                i += 1;
            } else {
                ops.push(Op::Add);
                j += 1;
            }
        }
    } else {
        ops.extend(std::iter::repeat_n(Op::Del, n));
        ops.extend(std::iter::repeat_n(Op::Add, m));
    }
    let (mut i, mut j) = (0, 0);
    for op in ops {
        let (ai, bj) = (pre + i, pre + j);
        match op {
            Op::Same => {
                out.push(Line {
                    op,
                    a: Some(ai + 1),
                    b: Some(bj + 1),
                    text: ma[i].into(),
                });
                i += 1;
                j += 1;
            }
            Op::Del => {
                out.push(Line {
                    op,
                    a: Some(ai + 1),
                    b: None,
                    text: ma[i].into(),
                });
                i += 1;
            }
            Op::Add => {
                out.push(Line {
                    op,
                    a: None,
                    b: Some(bj + 1),
                    text: mb[j].into(),
                });
                j += 1;
            }
        }
    }
    let (sa, sb) = (la.len() - suf, lb.len() - suf);
    for k in 0..suf {
        out.push(Line {
            op: Op::Same,
            a: Some(sa + k + 1),
            b: Some(sb + k + 1),
            text: la[sa + k].into(),
        });
    }
    out
}

fn sort_keys(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            Value::Object(
                keys.into_iter()
                    .map(|k| (k.clone(), sort_keys(&m[k])))
                    .collect(),
            )
        }
        Value::Array(a) => Value::Array(a.iter().map(sort_keys).collect()),
        other => other.clone(),
    }
}

/// JSON formatado, com as chaves em ordem (a ordem não conta como diferença).
/// Texto que não é JSON volta igual.
pub fn normalize(body: &str, sort: bool) -> String {
    match serde_json::from_str::<Value>(body) {
        Ok(v) => {
            let v = if sort { sort_keys(&v) } else { v };
            serde_json::to_string_pretty(&v).unwrap_or_else(|_| body.into())
        }
        Err(_) => body.into(),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Side {
    pub label: String,
    pub status: Option<u16>,
    pub elapsed_ms: Option<u64>,
    pub size: Option<usize>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HeaderDiff {
    pub name: String,
    pub a: Option<String>,
    pub b: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Comparison {
    pub a: Side,
    pub b: Side,
    /// Só os headers diferentes (data, tempo e afins ficam de fora).
    pub headers: Vec<HeaderDiff>,
    pub body: Vec<Line>,
    pub added: usize,
    pub removed: usize,
    /// Corpo e status iguais.
    pub same: bool,
}

/// Headers que mudam a cada resposta e só fariam barulho.
fn noisy(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "date"
            | "age"
            | "expires"
            | "last-modified"
            | "etag"
            | "x-request-id"
            | "x-correlation-id"
            | "cf-ray"
            | "x-amz-request-id"
            | "x-amzn-requestid"
            | "content-length"
            | "server-timing"
            | "report-to"
            | "nel"
            | "set-cookie"
    )
}

pub fn compare(
    a: (&str, Option<&Response>, Option<&str>),
    b: (&str, Option<&Response>, Option<&str>),
    sort_keys: bool,
) -> Comparison {
    let side = |(label, r, err): (&str, Option<&Response>, Option<&str>)| Side {
        label: label.into(),
        status: r.map(|r| r.status),
        elapsed_ms: r.map(|r| r.elapsed_ms),
        size: r.map(|r| r.size),
        error: err.map(String::from),
    };
    let mut headers = Vec::new();
    let get = |r: Option<&Response>, k: &str| {
        r.and_then(|r| {
            r.headers
                .iter()
                .find(|h| h.name.eq_ignore_ascii_case(k))
                .map(|h| h.value.clone())
        })
    };
    let mut names: Vec<String> = Vec::new();
    for r in [a.1, b.1].into_iter().flatten() {
        for h in &r.headers {
            let k = h.name.to_ascii_lowercase();
            if !noisy(&k) && !names.contains(&k) {
                names.push(k);
            }
        }
    }
    for n in names {
        let (va, vb) = (get(a.1, &n), get(b.1, &n));
        if va != vb {
            headers.push(HeaderDiff {
                name: n,
                a: va,
                b: vb,
            });
        }
    }
    let body_a =
        a.1.map(|r| normalize(&r.body, sort_keys))
            .unwrap_or_default();
    let body_b =
        b.1.map(|r| normalize(&r.body, sort_keys))
            .unwrap_or_default();
    let body = lines(&body_a, &body_b);
    let added = body.iter().filter(|l| l.op == Op::Add).count();
    let removed = body.iter().filter(|l| l.op == Op::Del).count();
    Comparison {
        same: added == 0 && removed == 0 && a.1.map(|r| r.status) == b.1.map(|r| r.status),
        a: side(a),
        b: side(b),
        headers,
        body,
        added,
        removed,
    }
}

/// Diff em texto (estilo `diff -u`, com 3 linhas de contexto), para a IA.
pub fn unified(c: &Comparison, max_lines: usize) -> String {
    let mut out = format!(
        "--- {} (status {})\n+++ {} (status {})\n",
        c.a.label,
        c.a.status
            .map(|s| s.to_string())
            .unwrap_or_else(|| "—".into()),
        c.b.label,
        c.b.status
            .map(|s| s.to_string())
            .unwrap_or_else(|| "—".into()),
    );
    let near: Vec<bool> = (0..c.body.len())
        .map(|i| {
            let lo = i.saturating_sub(3);
            let hi = (i + 3).min(c.body.len().saturating_sub(1));
            (lo..=hi).any(|k| c.body[k].op != Op::Same)
        })
        .collect();
    let mut n = 0;
    let mut gap = false;
    for (i, l) in c.body.iter().enumerate() {
        if !near[i] {
            gap = true;
            continue;
        }
        if gap {
            out.push_str("@@\n");
            gap = false;
        }
        let sign = match l.op {
            Op::Same => ' ',
            Op::Add => '+',
            Op::Del => '-',
        };
        out.push(sign);
        out.push_str(&l.text);
        out.push('\n');
        n += 1;
        if n >= max_lines {
            out.push_str("... (cortado)\n");
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ops(v: &[Line]) -> String {
        v.iter()
            .map(|l| match l.op {
                Op::Same => '=',
                Op::Add => '+',
                Op::Del => '-',
            })
            .collect()
    }

    #[test]
    fn diff_de_linhas() {
        let d = lines("a\nb\nc\nd\ne", "a\nB\nc\nd\nx\ne");
        assert_eq!(ops(&d), "=-+==+=");
        assert_eq!((d[1].a, d[2].b), (Some(2), Some(2)));
        assert_eq!(d.last().unwrap().a, Some(5));
        assert_eq!(d.last().unwrap().b, Some(6));
        assert_eq!(ops(&lines("", "a")), "+");
        assert_eq!(ops(&lines("a\nb", "a\nb")), "==");
    }

    #[test]
    fn json_sem_ordem_de_chaves() {
        let resp = |body: &str, status| Response {
            status,
            body: body.into(),
            headers: vec![
                crate::http::Header {
                    name: "Date".into(),
                    value: body.into(),
                },
                crate::http::Header {
                    name: "X-Versao".into(),
                    value: status.to_string(),
                },
            ],
            ..Default::default()
        };
        let a = resp(r#"{"b":1,"a":{"y":2,"x":1}}"#, 200);
        let b = resp(r#"{"a":{"x":1,"y":2},"b":1}"#, 200);
        let c = compare(("A", Some(&a), None), ("B", Some(&b), None), true);
        assert!(c.same, "{c:?}");
        assert!(c.headers.is_empty(), "Date não conta");
        let b2 = resp(r#"{"a":{"x":1,"y":3},"b":1}"#, 201);
        let c = compare(("dev", Some(&a), None), ("prod", Some(&b2), None), true);
        assert!(!c.same);
        assert_eq!((c.added, c.removed), (1, 1));
        assert_eq!(c.headers[0].name, "x-versao");
        let u = unified(&c, 100);
        assert!(u.contains("-    \"y\": 2\n+    \"y\": 3"), "{u}");
        assert!(u.starts_with("--- dev (status 200)\n+++ prod (status 201)"));
    }
}
