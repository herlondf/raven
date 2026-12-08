//! Relatórios do runner: JUnit XML (o CI mostra os testes) e HTML (para abrir
//! no navegador ou anexar).

use crate::RunReport;

fn xml(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            '\'' => "&apos;".to_string(),
            c => c.to_string(),
        })
        .collect()
}

/// JUnit: uma `testsuite` por requisição (e volta), um `testcase` por teste.
/// Requisição sem testes que falhou (rede, script) vira um caso com `error`.
pub fn junit(r: &RunReport) -> String {
    let secs = |ms: Option<u64>| format!("{:.3}", ms.unwrap_or(0) as f64 / 1000.0);
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let errors = r.items.iter().filter(|i| i.error.is_some()).count();
    out.push_str(&format!(
        "<testsuites name=\"Raven: {}\" tests=\"{}\" failures=\"{}\" errors=\"{errors}\" time=\"{}\">\n",
        xml(if r.target.is_empty() { "tudo" } else { &r.target }),
        r.tests.max(r.requests),
        r.failed_tests,
        secs(Some(r.duration_ms)),
    ));
    for item in &r.items {
        let suite = if r.iterations > 1 {
            format!("{} [volta {}]", item.path, item.iteration + 1)
        } else {
            item.path.clone()
        };
        let failures = item.tests.iter().filter(|t| !t.passed).count();
        let n = item.tests.len().max(1);
        out.push_str(&format!(
            "  <testsuite name=\"{}\" tests=\"{n}\" failures=\"{failures}\" errors=\"{}\" time=\"{}\">\n",
            xml(&suite),
            usize::from(item.error.is_some()),
            secs(item.elapsed_ms),
        ));
        let class = xml(&format!("{} {}", item.method, item.name));
        if let Some(e) = &item.error {
            out.push_str(&format!(
                "    <testcase classname=\"{class}\" name=\"requisição\" time=\"{}\">\n      <error message=\"{}\"/>\n    </testcase>\n",
                secs(item.elapsed_ms),
                xml(e)
            ));
        } else if item.tests.is_empty() {
            out.push_str(&format!(
                "    <testcase classname=\"{class}\" name=\"status {}\" time=\"{}\"/>\n",
                item.status.map(|s| s.to_string()).unwrap_or_default(),
                secs(item.elapsed_ms)
            ));
        }
        for t in &item.tests {
            if t.passed {
                out.push_str(&format!(
                    "    <testcase classname=\"{class}\" name=\"{}\"/>\n",
                    xml(&t.name)
                ));
            } else {
                out.push_str(&format!(
                    "    <testcase classname=\"{class}\" name=\"{}\">\n      <failure message=\"{}\"/>\n    </testcase>\n",
                    xml(&t.name),
                    xml(t.error.as_deref().unwrap_or("falhou"))
                ));
            }
        }
        out.push_str("  </testsuite>\n");
    }
    out.push_str("</testsuites>\n");
    out
}

/// Página única, sem nada externo.
pub fn html(r: &RunReport) -> String {
    let status = |s: Option<u16>| match s {
        Some(s) => format!("<span class=\"st s{}\">{s}</span>", s / 100),
        None => "<span class=\"st s5\">—</span>".into(),
    };
    let mut rows = String::new();
    for item in &r.items {
        let mut detail = String::new();
        if let Some(e) = &item.error {
            detail.push_str(&format!("<div class=\"err\">{}</div>", xml(e)));
        }
        for t in &item.tests {
            detail.push_str(&format!(
                "<div class=\"t {}\">{} {}{}</div>",
                if t.passed { "ok" } else { "no" },
                if t.passed { "✓" } else { "✗" },
                xml(&t.name),
                t.error
                    .as_ref()
                    .filter(|_| !t.passed)
                    .map(|e| format!(" <span class=\"why\">{}</span>", xml(e)))
                    .unwrap_or_default()
            ));
        }
        rows.push_str(&format!(
            "<tr class=\"{}\"><td>{}</td><td class=\"m\">{}</td><td>{}<div class=\"p\">{}</div>{detail}</td><td>{}</td><td class=\"n\">{}</td></tr>\n",
            if item.passed { "pass" } else { "fail" },
            if r.iterations > 1 { (item.iteration + 1).to_string() } else { String::new() },
            xml(&item.method),
            xml(&item.name),
            xml(&item.path),
            status(item.status),
            item.elapsed_ms.map(|m| format!("{m} ms")).unwrap_or_default(),
        ));
    }
    let title = format!(
        "Raven: {}",
        if r.target.is_empty() {
            "tudo"
        } else {
            &r.target
        }
    );
    format!(
        r#"<!DOCTYPE html>
<html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title}</title>
<style>
:root {{ color-scheme: light dark; --ok: #1f8a46; --no: #c62f3f; --muted: #888; }}
body {{ font: 14px/1.5 system-ui, sans-serif; margin: 32px auto; max-width: 1000px; padding: 0 16px; }}
h1 {{ font-size: 22px; margin: 0 0 4px; }}
.sum {{ display: flex; gap: 10px; flex-wrap: wrap; margin: 12px 0 20px; }}
.sum span {{ padding: 4px 10px; border-radius: 6px; background: color-mix(in srgb, currentColor 8%, transparent); }}
.res {{ font-weight: 700; color: {color}; }}
table {{ width: 100%; border-collapse: collapse; }}
td, th {{ text-align: left; padding: 8px; border-bottom: 1px solid color-mix(in srgb, currentColor 15%, transparent); vertical-align: top; }}
th {{ font-size: 12px; color: var(--muted); text-transform: uppercase; }}
.m {{ font: 700 12px ui-monospace, monospace; }}
.p {{ font: 12px ui-monospace, monospace; color: var(--muted); }}
.n {{ white-space: nowrap; color: var(--muted); }}
tr.fail td:first-child {{ box-shadow: inset 3px 0 var(--no); }}
.t {{ font-size: 13px; }} .t.ok {{ color: var(--ok); }} .t.no {{ color: var(--no); }}
.why, .err {{ font: 12px ui-monospace, monospace; color: var(--no); }}
.st {{ font-weight: 700; }} .s2 {{ color: var(--ok); }} .s3 {{ color: #2f6fd6; }} .s4 {{ color: #c77d00; }} .s5 {{ color: var(--no); }}
footer {{ margin-top: 24px; font-size: 12px; color: var(--muted); }}
</style></head><body>
<h1>{title}</h1>
<div class="sum">
<span class="res">{result}</span>
<span>{requests} requisições · {freq} com falha</span>
<span>{passed_tests}/{tests} testes</span>
<span>{iterations} volta(s)</span>
<span>{duration} ms</span>
<span>ambiente {env}</span>
</div>
<table><thead><tr><th>{iter_head}</th><th></th><th>Requisição</th><th>Status</th><th>Tempo</th></tr></thead>
<tbody>
{rows}</tbody></table>
<footer>Gerado pelo Raven.</footer>
</body></html>
"#,
        color = if r.passed { "var(--ok)" } else { "var(--no)" },
        result = if r.passed { "Passou" } else { "Falhou" },
        requests = r.requests,
        freq = r.failed_requests,
        passed_tests = r.tests - r.failed_tests,
        tests = r.tests,
        iterations = r.iterations,
        duration = r.duration_ms,
        env = xml(r.environment.as_deref().unwrap_or("nenhum")),
        iter_head = if r.iterations > 1 { "Volta" } else { "" },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RunItem;
    use crate::script::TestResult;

    fn report() -> RunReport {
        RunReport {
            target: "api".into(),
            environment: Some("dev".into()),
            iterations: 1,
            items: vec![
                RunItem {
                    iteration: 0,
                    path: "api/a.yaml".into(),
                    name: "A <b>".into(),
                    method: "GET".into(),
                    status: Some(200),
                    elapsed_ms: Some(12),
                    error: None,
                    tests: vec![
                        TestResult {
                            name: "ok".into(),
                            passed: true,
                            error: None,
                        },
                        TestResult {
                            name: "nome & sobrenome".into(),
                            passed: false,
                            error: Some("esperado \"Ana\"".into()),
                        },
                    ],
                    passed: false,
                },
                RunItem {
                    iteration: 0,
                    path: "api/b.yaml".into(),
                    name: "B".into(),
                    method: "POST".into(),
                    status: None,
                    elapsed_ms: None,
                    error: Some("conexão recusada".into()),
                    tests: vec![],
                    passed: false,
                },
            ],
            requests: 2,
            failed_requests: 2,
            tests: 2,
            failed_tests: 1,
            duration_ms: 30,
            passed: false,
        }
    }

    #[test]
    fn junit_valido_e_escapado() {
        let x = junit(&report());
        assert!(
            x.contains("<testsuite name=\"api/a.yaml\" tests=\"2\" failures=\"1\""),
            "{x}"
        );
        assert!(x.contains("classname=\"GET A &lt;b&gt;\""), "{x}");
        assert!(
            x.contains("<failure message=\"esperado &quot;Ana&quot;\"/>"),
            "{x}"
        );
        assert!(x.contains("<error message=\"conexão recusada\"/>"), "{x}");
        assert_eq!(
            x.matches("<testsuite ").count(),
            x.matches("</testsuite>").count()
        );
    }

    #[test]
    fn html_mostra_resumo() {
        let h = html(&report());
        assert!(h.contains("Falhou") && h.contains("1/2 testes") && h.contains("A &lt;b&gt;"));
        assert!(h.contains("nome &amp; sobrenome"));
    }
}
