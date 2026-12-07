use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("método HTTP inválido: {0}")]
    InvalidMethod(String),

    #[error("URL inválida: {url} ({reason})")]
    InvalidUrl { url: String, reason: String },

    #[error("header inválido: {0}")]
    InvalidHeader(String),

    #[error("falha na requisição: {0}")]
    Http(#[from] reqwest::Error),

    #[error("não foi possível ler ou gravar {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("YAML inválido em {path}: {source}")]
    Yaml {
        path: PathBuf,
        source: serde_yaml_ng::Error,
    },
}
