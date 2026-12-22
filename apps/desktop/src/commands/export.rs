use std::time::Instant;

use archa_api::dto::{ExportDocumentRequest, ExportWebsiteRequest};
use archa_api::{ExportOutcome, JobId, WebsiteWriteOutcome};
use tauri::{AppHandle, State};

use super::CommandError;
use crate::{events, notifications, state::AppState};

/// Renders and writes the file itself (no bytes cross the IPC), emitting `export:progress` while it runs.
/// `async` so the export runs off the main thread and `cancel_export` can arrive meanwhile.
#[tauri::command(async)]
pub fn export_document(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ExportDocumentRequest,
) -> Result<ExportOutcome, CommandError> {
    let mut on_progress = events::export_progress_sink(app.clone());
    let started = Instant::now();
    let outcome = state
        .api
        .export_document_to_file(&request, &mut on_progress)?;
    notifications::export_finished(&app, &outcome, started.elapsed());
    Ok(outcome)
}

/// Exports frames as a static responsive website directory (and optional `.zip`), emitting `export:progress`.
/// Refuses arbitrary paths not returned by the native `pick_folder` dialog in this session.
#[tauri::command(async)]
pub fn export_website(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ExportWebsiteRequest,
) -> Result<WebsiteWriteOutcome, CommandError> {
    let canon = std::fs::canonicalize(&request.dir)
        .unwrap_or_else(|_| std::path::PathBuf::from(&request.dir));
    let allowed = state
        .picked_dirs
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains(&canon);
    if !allowed {
        return Err(archa_api::ToolError::BadInput {
            tool: "export_website",
            reason: "export folder must be selected through the folder picker dialog".to_owned(),
        }
        .into());
    }
    let mut on_progress = events::export_progress_sink(app);
    Ok(state
        .api
        .export_website_to_dir(&request, &mut on_progress)?)
}

/// Returns whether a job with that id was running.
#[tauri::command]
pub fn cancel_export(state: State<'_, AppState>, job_id: JobId) -> bool {
    state.api.cancel_export(&job_id)
}
