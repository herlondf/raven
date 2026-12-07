//! Monitors: rodam uma pasta de tempos em tempos enquanto o app está aberto (fase 7).

use serde::{Deserialize, Serialize};

/// Resultados guardados por monitor.
pub const KEEP: usize = 50;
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

#[derive(Debug, Clone, Serialize)]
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
}

#[derive(Debug, Clone, Serialize)]
pub struct MonitorState {
    pub config: MonitorConfig,
    pub running: bool,
    pub results: Vec<MonitorResult>,
}
