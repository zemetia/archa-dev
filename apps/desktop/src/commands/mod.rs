//! Tauri commands: the only surface the UI can call. Each is 3-5 lines over `archa-api`.

use serde::Serialize;

pub mod agent;
pub mod browser;
pub mod documents;
pub mod export;
pub mod files;

/// Serialisable error returned to the UI: `{ code, message }`.
#[derive(Debug, Serialize)]
pub struct CommandError {
    code: &'static str,
    message: String,
}

impl From<archa_api::ApiError> for CommandError {
    fn from(e: archa_api::ApiError) -> Self {
        Self {
            code: e.code(),
            message: e.to_string(),
        }
    }
}
