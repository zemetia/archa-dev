use archa_api::{ChromaKeyRequest, ChromaKeyResponse, ProcessImageRequest, ProcessImageResponse};
use tauri::State;

use super::CommandError;
use crate::state::AppState;

#[tauri::command(async)]
pub fn chroma_key_image(
    state: State<'_, AppState>,
    request: ChromaKeyRequest,
) -> Result<ChromaKeyResponse, CommandError> {
    Ok(state.api.chroma_key_image(&request)?)
}

#[tauri::command(async)]
pub fn process_image(
    state: State<'_, AppState>,
    request: ProcessImageRequest,
) -> Result<ProcessImageResponse, CommandError> {
    Ok(state.api.process_image(&request)?)
}
