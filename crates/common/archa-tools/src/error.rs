use thiserror::Error;

#[derive(Debug, Error)]
pub enum ToolError {
    #[error("unknown tool: {0}")]
    Unknown(String),
    #[error("bad input for {tool}: {reason}")]
    BadInput { tool: &'static str, reason: String },
    #[error("this tool works on a document: pass its id as `document`")]
    NeedsDocument,
    #[error("the in-app browser is not available in this host")]
    BrowserUnavailable,
    #[error("browser: {0}")]
    Browser(String),
}

pub type Result<T, E = ToolError> = std::result::Result<T, E>;
