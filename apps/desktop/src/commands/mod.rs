//! Tauri commands: the only surface the UI can call. Each is 3-5 lines over `archa-api`.

use serde::Serialize;

pub mod accounts;
pub mod agent;
pub mod assets;
pub mod browser;
pub mod documents;
pub mod export;
pub mod files;
pub mod glossary;
pub mod imaging;
pub mod plugins;
pub mod skills;
pub mod video;

/// Serialisable error returned to the UI: `{ code, message }`.
#[derive(Debug, Serialize)]
pub struct CommandError {
    code: &'static str,
    message: String,
}

impl CommandError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl From<archa_api::ApiError> for CommandError {
    fn from(e: archa_api::ApiError) -> Self {
        Self {
            code: e.code(),
            message: e.to_string(),
        }
    }
}

impl From<archa_tauri_browser::BrowserError> for CommandError {
    fn from(e: archa_tauri_browser::BrowserError) -> Self {
        Self {
            code: "browser",
            message: e.to_string(),
        }
    }
}

impl From<archa_api::ToolError> for CommandError {
    fn from(e: archa_api::ToolError) -> Self {
        archa_api::ApiError::from(e).into()
    }
}
