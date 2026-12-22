use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AiError {
    #[error("no API key configured for provider {0}")]
    MissingKey(&'static str),
    #[error("request has no messages")]
    EmptyRequest,
    #[error("agent loop is not implemented yet")]
    NotImplemented,
    #[error("{0}")]
    NotConfigured(String),
    #[error("{0}")]
    Unsupported(String),
    #[error("authentication failed: {0}")]
    Auth(String),
    #[error("credits exhausted: {0}")]
    Credits(String),
    #[error("rate limited: {0}")]
    RateLimit(String),
    #[error("request timed out: {0}")]
    Timeout(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("bad provider response: {0}")]
    BadResponse(String),
    #[error("provider error: {0}")]
    Provider(String),
    #[error("cancelled")]
    Cancelled,
    #[error("keyring error: {0}")]
    Keyring(String),
    #[error("store error: {0}")]
    Store(String),
    #[error("agent error: {0}")]
    Agent(String),
}

impl AiError {
    /// Stable error code matching Electron's `PROVIDER_*` codes where applicable.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::MissingKey(_) => "PROVIDER_NO_KEY",
            Self::EmptyRequest => "PROVIDER_BAD_REQUEST",
            Self::NotImplemented => "NOT_IMPLEMENTED",
            Self::NotConfigured(_) => "PROVIDER_NOT_CONFIGURED",
            Self::Unsupported(_) => "PROVIDER_UNSUPPORTED",
            Self::Auth(_) => "PROVIDER_AUTH",
            Self::Credits(_) => "PROVIDER_CREDITS",
            Self::RateLimit(_) => "PROVIDER_RATE_LIMIT",
            Self::Timeout(_) => "PROVIDER_TIMEOUT",
            Self::Network(_) => "PROVIDER_NETWORK",
            Self::BadResponse(_) => "PROVIDER_BAD_RESPONSE",
            Self::Provider(_) => "PROVIDER_PROVIDER",
            Self::Cancelled => "PROVIDER_CANCELLED",
            Self::Keyring(_) => "KEYRING_ERROR",
            Self::Store(_) => "AI_STORE_ERROR",
            Self::Agent(_) => "AGENT_ERROR",
        }
    }
}

pub type Result<T, E = AiError> = std::result::Result<T, E>;
