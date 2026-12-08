//! Monitors: rodam uma pasta de tempos em tempos enquanto o app está aberto (fase 7).

use serde::{Deserialize, Serialize};

/// Resultados na memória por monitor (sem histórico ligado).
pub const KEEP: usize = 50;
/// Rodadas guardadas no banco por monitor (gráficos).
pub const KEEP_STORED: usize = 500;
/// Rodadas que a tela recebe.
pub const SHOWN: usize = 200;
/// Menor intervalo aceito.
pub const MIN_INTERVAL_SECS: u64 = 5;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonitorConfig {
    pub name: String,
    /// Pasta ou requisição, relativo a `collections/`. `""` = todas.
    #[serde(default)]
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    pub interval_secs: u64,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

/// Tempo de uma requisição numa rodada.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestTiming {
    pub path: String,
    pub name: String,
    pub elapsed_ms: Option<u64>,
    pub passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorResult {
    pub monitor: String,
    pub ts: i64,
    pub passed: bool,
    pub requests: usize,
    pub failed_requests: usize,
    pub failed_tests: usize,
    pub duration_ms: u64,
    /// Primeira falha, para a notificação.
    pub summary: Option<String>,
    pub error: Option<String>,
    #[serde(default)]
    pub timings: Vec<RequestTiming>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonitorState {
    pub config: MonitorConfig,
    pub running: bool,
    /// Mais recentes primeiro.
    pub results: Vec<MonitorResult>,
    pub stats: MonitorStats,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct RequestStats {
    pub path: String,
    pub name: String,
    pub runs: usize,
    pub failures: usize,
    pub avg_ms: u64,
    pub p95_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MonitorStats {
    pub runs: usize,
    /// % de rodadas que passaram (0 a 100).
    pub uptime: f64,
    pub avg_ms: u64,
    pub p50_ms: u64,
    pub p95_ms: u64,
    /// Pior primeiro.
    pub requests: Vec<RequestStats>,
}

/// Percentil pelo método do posto mais próximo (lista já ordenada).
fn percentile(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

pub fn stats(results: &[MonitorResult]) -> MonitorStats {
    if results.is_empty() {
        return MonitorStats::default();
    }
    let passed = results.iter().filter(|r| r.passed).count();
    // Rodada que nem chegou a rodar (erro) não entra nos tempos.
    let mut d: Vec<u64> = results
        .iter()
        .filter(|r| r.error.is_none())
        .map(|r| r.duration_ms)
        .collect();
    d.sort_unstable();
    let avg = |v: &[u64]| {
        if v.is_empty() {
            0
        } else {
            v.iter().sum::<u64>() / v.len() as u64
        }
    };
    let mut by: indexmap::IndexMap<String, (String, Vec<u64>, usize, usize)> =
        indexmap::IndexMap::new();
    // Do mais antigo para o mais novo: o nome que fica é o mais recente.
    for r in results.iter().rev() {
        for t in &r.timings {
            let e = by
                .entry(t.path.clone())
                .or_insert_with(|| (t.name.clone(), Vec::new(), 0, 0));
            e.0 = t.name.clone();
            if let Some(ms) = t.elapsed_ms {
                e.1.push(ms);
            }
            e.2 += 1;
            if !t.passed {
                e.3 += 1;
            }
        }
    }
    let mut requests: Vec<RequestStats> = by
        .into_iter()
        .map(|(path, (name, mut times, runs, failures))| {
            times.sort_unstable();
            RequestStats {
                path,
                name,
                runs,
                failures,
                avg_ms: avg(&times),
                p95_ms: percentile(&times, 95.0),
            }
        })
        .collect();
    requests.sort_by(|a, b| b.failures.cmp(&a.failures).then(b.p95_ms.cmp(&a.p95_ms)));
    MonitorStats {
        runs: results.len(),
        uptime: (passed as f64 * 1000.0 / results.len() as f64).round() / 10.0,
        avg_ms: avg(&d),
        p50_ms: percentile(&d, 50.0),
        p95_ms: percentile(&d, 95.0),
        requests,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(passed: bool, ms: u64, a: u64, b: Option<u64>) -> MonitorResult {
        MonitorResult {
            monitor: "m".into(),
            ts: 0,
            passed,
            requests: 2,
            failed_requests: usize::from(!passed),
            failed_tests: 0,
            duration_ms: ms,
            summary: None,
            error: None,
            timings: vec![
                RequestTiming {
                    path: "a.yaml".into(),
                    name: "A".into(),
                    elapsed_ms: Some(a),
                    passed: true,
                },
                RequestTiming {
                    path: "b.yaml".into(),
                    name: "B".into(),
                    elapsed_ms: b,
                    passed,
                },
            ],
        }
    }

    #[test]
    fn estatisticas() {
        assert_eq!(stats(&[]), MonitorStats::default());
        let rs: Vec<_> = (1..=20)
            .map(|i| run(i % 10 != 0, i * 10, i, (i % 10 != 0).then_some(i * 2)))
            .collect();
        let s = stats(&rs);
        assert_eq!(s.runs, 20);
        assert_eq!(s.uptime, 90.0);
        assert_eq!((s.p50_ms, s.p95_ms, s.avg_ms), (100, 190, 105));
        // B falhou 2 vezes: vem primeiro.
        assert_eq!(s.requests[0].name, "B");
        assert_eq!((s.requests[0].runs, s.requests[0].failures), (20, 2));
        assert_eq!(s.requests[1].avg_ms, 10);
        assert_eq!(percentile(&[5], 95.0), 5);
    }
}
