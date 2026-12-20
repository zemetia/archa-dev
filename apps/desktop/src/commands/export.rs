use archa_api::{ExportFormat, ExportProgress, Id, QualityPreset};
use tauri::{AppHandle, State};

use super::CommandError;
use crate::{events, state::AppState};

/// Returns the exported bytes and emits `export:progress` while it runs.
/// Large exports will move to a file path / `ipc::Response` once real.
#[tauri::command]
pub fn export_document(
    app: AppHandle,
    state: State<'_, AppState>,
    id: Id,
    format: ExportFormat,
    quality: QualityPreset,
) -> Result<Vec<u8>, CommandError> {
    let mut on_progress = |p: ExportProgress| events::emit_export_progress(&app, &p);
    Ok(state
        .api
        .export_document_with_progress(&id, format, quality, &mut on_progress)?)
}
