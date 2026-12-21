use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BrowserError {
    #[error("CDP is not available on this platform/webview yet: {0}")]
    Unsupported(&'static str),
    #[error("CDP call failed: {0}")]
    Cdp(String),
    #[error("browser panel: {0}")]
    Panel(String),
}

impl From<BrowserError> for archa_tools::ToolError {
    fn from(e: BrowserError) -> Self {
        Self::Browser(e.to_string())
    }
}

pub type Result<T, E = BrowserError> = std::result::Result<T, E>;
