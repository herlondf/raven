//! Ajustes da IA guardados pelo app (um provedor escolhido por vez) e a conversão
//! para [`Provider`].

use serde::{Deserialize, Serialize};

use crate::{AiError, Destination, Provider, anthropic};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Anthropic,
    Openai,
    Gemini,
    Local,
    Cli,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LocalKind {
    Ollama,
    Openai,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    /// Desligada até o usuário ligar: nada é enviado antes disso.
    pub enabled: bool,
    pub provider: Kind,
    pub anthropic_key: String,
    pub anthropic_model: String,
    /// low, medium ou high.
    pub effort: String,
    pub openai_key: String,
    pub openai_model: String,
    pub gemini_key: String,
    pub gemini_model: String,
    pub local_kind: LocalKind,
    pub local_url: String,
    pub local_model: String,
    pub local_key: String,
    pub cli_command: String,
    /// Contexto máximo por pedido, em KB.
    pub max_kb: usize,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: Kind::Anthropic,
            anthropic_key: String::new(),
            anthropic_model: crate::DEFAULT_ANTHROPIC_MODEL.into(),
            effort: "medium".into(),
            openai_key: String::new(),
            openai_model: String::new(),
            gemini_key: String::new(),
            gemini_model: String::new(),
            local_kind: LocalKind::Ollama,
            local_url: crate::DEFAULT_OLLAMA_URL.into(),
            local_model: String::new(),
            local_key: String::new(),
            cli_command: "claude -p".into(),
            max_kb: 48,
        }
    }
}

impl AiSettings {
    /// O provedor escolhido. `for_listing` aceita modelo vazio (para listar modelos).
    pub fn provider(&self, for_listing: bool) -> Result<Provider, AiError> {
        let need_model = |m: &str| {
            if m.trim().is_empty() && !for_listing {
                Err(AiError::Missing("modelo"))
            } else {
                Ok(m.trim().to_string())
            }
        };
        let need_key = |k: &str| {
            if k.trim().is_empty() {
                Err(AiError::Missing("chave da API"))
            } else {
                Ok(k.trim().to_string())
            }
        };
        Ok(match self.provider {
            Kind::Anthropic => Provider::Anthropic {
                url: anthropic::DEFAULT_URL.into(),
                auth: anthropic::Auth::Key(need_key(&self.anthropic_key)?),
                model: if self.anthropic_model.trim().is_empty() {
                    crate::DEFAULT_ANTHROPIC_MODEL.into()
                } else {
                    self.anthropic_model.trim().into()
                },
                effort: match self.effort.as_str() {
                    "low" => anthropic::Effort::Low,
                    "high" => anthropic::Effort::High,
                    _ => anthropic::Effort::Medium,
                },
            },
            Kind::Openai => Provider::OpenAi {
                url: crate::OPENAI_PLATFORM_URL.into(),
                key: need_key(&self.openai_key)?,
                model: need_model(&self.openai_model)?,
            },
            Kind::Gemini => Provider::OpenAi {
                url: crate::GEMINI_URL.into(),
                key: need_key(&self.gemini_key)?,
                model: need_model(&self.gemini_model)?,
            },
            Kind::Local => match self.local_kind {
                LocalKind::Ollama => Provider::Ollama {
                    url: self.local_url.trim().trim_end_matches('/').into(),
                    model: need_model(&self.local_model)?,
                },
                LocalKind::Openai => Provider::OpenAi {
                    url: self.local_url.trim().trim_end_matches('/').into(),
                    key: self.local_key.trim().into(),
                    model: need_model(&self.local_model)?,
                },
            },
            Kind::Cli => {
                if self.cli_command.trim().is_empty() {
                    return Err(AiError::Missing("comando"));
                }
                Provider::Command {
                    command: self.cli_command.trim().into(),
                }
            }
        })
    }
}

/// Texto curto de para onde vão os dados ("Nuvem · Anthropic", "Local · localhost:11434").
pub fn destination_label(d: &Destination) -> String {
    match d {
        Destination::Local { host } => format!("Local · {host}"),
        Destination::Remote { name } => format!("Nuvem · {name}"),
        Destination::Tool { program, service } => match service {
            Some(s) => format!("{program} → {s}"),
            None => program.clone(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provedor_de_cada_tipo() {
        let mut s = AiSettings::default();
        assert!(matches!(s.provider(false), Err(AiError::Missing(_))));
        s.anthropic_key = "sk-ant-x".into();
        assert!(matches!(s.provider(false), Ok(Provider::Anthropic { .. })));
        s.provider = Kind::Gemini;
        s.gemini_key = "AIza".into();
        assert!(s.provider(false).is_err());
        assert!(
            matches!(s.provider(true), Ok(Provider::OpenAi { url, .. }) if url == crate::GEMINI_URL)
        );
        s.provider = Kind::Local;
        s.local_model = "llama3.1".into();
        assert!(matches!(s.provider(false), Ok(Provider::Ollama { .. })));
        s.provider = Kind::Cli;
        assert!(matches!(s.provider(false), Ok(Provider::Command { .. })));
    }

    #[test]
    fn json_da_tela() {
        let s: AiSettings =
            serde_json::from_str(r#"{"enabled":true,"provider":"local","local_kind":"openai"}"#)
                .unwrap();
        assert!(s.enabled);
        assert_eq!(s.provider, Kind::Local);
        assert_eq!(s.local_kind, LocalKind::Openai);
        assert_eq!(s.max_kb, 48);
    }
}
