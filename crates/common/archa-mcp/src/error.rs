use thiserror::Error;

#[derive(Debug, Error)]
pub enum McpError {
    #[error("stdio: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T, E = McpError> = std::result::Result<T, E>;
