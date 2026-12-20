use archa_api::ExportProgress;
use tauri::{AppHandle, Emitter};

/// Event names are the contract with `ui/src/**/api`. Keep in sync with `packages/platform`.
pub const DOCUMENT_CHANGED: &str = "document:changed";
pub const EXPORT_PROGRESS: &str = "export:progress";

pub fn emit_document_changed(app: &AppHandle, id: &str) {
    if let Err(e) = app.emit(DOCUMENT_CHANGED, id) {
        tracing::warn!(error = %e, "failed to emit {DOCUMENT_CHANGED}");
    }
}

pub fn emit_export_progress(app: &AppHandle, progress: &ExportProgress) {
    if let Err(e) = app.emit(EXPORT_PROGRESS, progress) {
        tracing::warn!(error = %e, "failed to emit {EXPORT_PROGRESS}");
    }
}
