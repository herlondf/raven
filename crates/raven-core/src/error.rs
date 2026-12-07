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

    #[error("nenhum workspace aberto")]
    NoWorkspace,

    #[error("não é um workspace do Raven (falta raven.yaml): {0}")]
    NotAWorkspace(PathBuf),

    #[error("caminho inválido: {0}")]
    InvalidPath(String),

    #[error("não encontrado: {0}")]
    NotFound(String),

    #[error("já existe: {0}")]
    AlreadyExists(String),

    #[error("erro no script: {0}")]
    Script(String),

    #[error("{0}")]
    Other(String),
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::Io {
            path: path.into(),
            source,
        }
    }
}
