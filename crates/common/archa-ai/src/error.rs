use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AiError {
    #[error("no API key configured for provider {0}")]
    MissingKey(&'static str),
    #[error("request has no messages")]
    EmptyRequest,
    #[error("agent loop is not implemented yet")]
    NotImplemented,
}

pub type Result<T, E = AiError> = std::result::Result<T, E>;
