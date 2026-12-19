use archa_api::{ExportFormat, Id, QualityPreset};
use tauri::State;

use super::CommandError;
use crate::state::AppState;

/// Returns the exported bytes. Large exports will move to a file path / `ipc::Response` once real.
#[tauri::command]
pub fn export_document(
    state: State<'_, AppState>,
    id: Id,
    format: ExportFormat,
    quality: QualityPreset,
) -> Result<Vec<u8>, CommandError> {
    Ok(state.api.export_document(&id, format, quality)?)
}
