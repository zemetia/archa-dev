use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BrowserError {
    #[error("CDP is not available on this platform/webview yet: {0}")]
    Unsupported(&'static str),
    #[error("CDP call failed: {0}")]
    Cdp(String),
}

pub type Result<T, E = BrowserError> = std::result::Result<T, E>;
