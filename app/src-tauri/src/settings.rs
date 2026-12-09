//! Configurações do app (não do workspace): `settings.json` na pasta de config.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const DEFAULT_MCP_PORT: u16 = 7717;
const RECENT_MAX: usize = 8;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub last_workspace: Option<PathBuf>,
    pub recent: Vec<PathBuf>,
    /// MCP fica desligado até o usuário ligar.
    pub mcp_enabled: bool,
    pub mcp_port: u16,
    /// Provedor de IA do assistente (as chaves ficam aqui; o arquivo é só do usuário).
    pub ai: raven_ai::settings::AiSettings,
    /// Pasta do Raven, onde os workspaces moram. Vazio: ~/Raven.
    pub home: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            last_workspace: None,
            recent: Vec::new(),
            mcp_enabled: false,
            mcp_port: DEFAULT_MCP_PORT,
            ai: Default::default(),
            home: None,
        }
    }
}

impl Settings {
    pub fn home(&self) -> PathBuf {
        self.home
            .clone()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(raven_core::home::default_home)
    }

    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self).unwrap())?;
        // Tem chaves de API: só o dono lê.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    }

    /// `RAVEN_MCP=1` e `RAVEN_MCP_PORT` valem para esta execução (automação).
    pub fn apply_env(&mut self) {
        if let Ok(v) = std::env::var("RAVEN_MCP") {
            self.mcp_enabled = v == "1";
        }
        if let Some(p) = std::env::var("RAVEN_MCP_PORT")
            .ok()
            .and_then(|p| p.parse().ok())
        {
            self.mcp_port = p;
        }
    }

    pub fn remember(&mut self, root: &Path) {
        self.last_workspace = Some(root.into());
        self.recent.retain(|p| p != root);
        self.recent.insert(0, root.into());
        self.recent.truncate(RECENT_MAX);
    }
}

/// Grava legível só pelo dono (o token do MCP está dentro).
pub fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(text.as_bytes())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, text)
    }
}
