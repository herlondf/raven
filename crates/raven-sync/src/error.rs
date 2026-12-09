//! Erros do login e da sincronização, com mensagens curtas para o usuário.

/// Tudo o que pode dar errado no login, no Drive e na criptografia.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SyncError {
    #[error("nenhum cliente OAuth do Google configurado")]
    SemCliente,
    #[error("login cancelado")]
    Cancelado,
    #[error("o login expirou: o navegador não voltou a tempo")]
    TempoEsgotado,
    #[error("login recusado: a resposta não corresponde a este pedido")]
    EstadoInvalido,
    #[error("falha no login: {0}")]
    Login(String),
    /// O usuário não marcou o acesso ao Drive na página de consentimento.
    #[error(
        "o Google não permitiu que o Raven guarde as configurações no seu Drive. Entre de novo e, na página do Google, marque \"Ver, criar e excluir os próprios dados de configuração no Google Drive\""
    )]
    SemDrive,
    /// O Google não mandou refresh token (o app já tinha acesso).
    #[error(
        "o Google não liberou o acesso offline. Remova o Raven em myaccount.google.com/permissions e entre de novo"
    )]
    SemRefreshToken,
    /// O refresh token expirou ou foi revogado.
    #[error("entre de novo na conta Google: {0}")]
    EntrarDeNovo(String),
    #[error("sem permissão no Google (a API do Drive está ativada?): {0}")]
    SemPermissao(String),
    #[error("erro HTTP {status}: {detalhe}")]
    Http { status: u16, detalhe: String },
    #[error("erro de rede: {0}")]
    Rede(String),
    #[error("resposta inesperada do Google")]
    RespostaInvalida,
    #[error("os dados sincronizados estão danificados: {0}")]
    Danificado(String),
    #[error(
        "os dados sincronizados foram gravados por um Raven mais novo; atualize o Raven para sincronizar"
    )]
    FormatoNovo,
    #[error("senha de sincronização errada")]
    SenhaErrada,
    #[error("a senha de sincronização precisa ter pelo menos {0} caracteres")]
    SenhaCurta(usize),
    #[error("erro de criptografia: {0}")]
    Cripto(String),
    #[error("erro de arquivo: {0}")]
    Arquivo(String),
}

pub type Result<T> = std::result::Result<T, SyncError>;
