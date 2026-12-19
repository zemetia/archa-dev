use thiserror::Error;

#[derive(Debug, Error)]
pub enum ToolError {
    #[error("unknown tool: {0}")]
    Unknown(String),
    #[error("bad input for {tool}: {reason}")]
    BadInput { tool: &'static str, reason: String },
}

pub type Result<T, E = ToolError> = std::result::Result<T, E>;
