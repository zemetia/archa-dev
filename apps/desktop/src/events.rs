use archa_api::ExportProgress;
use tauri::{AppHandle, Emitter};

/// Event names are the contract with `packages/platform/src/tauri.ts`. Keep in sync.
pub const DOCUMENT_CHANGED: &str = "document:changed";
/// Payload: number of connected local IPC clients (MCP proxies).
pub const AGENTS_CHANGED: &str = "agents:changed";
/// Payload: `ExportProgress` (carries `job_id`, so the UI can show one bar per running export).
pub const EXPORT_PROGRESS: &str = "export:progress";

pub fn emit_document_changed(app: &AppHandle, id: &str) {
    if let Err(e) = app.emit(DOCUMENT_CHANGED, id) {
        tracing::warn!(error = %e, "failed to emit {DOCUMENT_CHANGED}");
    }
}

pub fn emit_agents_changed(app: &AppHandle, count: usize) {
    if let Err(e) = app.emit(AGENTS_CHANGED, count) {
        tracing::warn!(error = %e, "failed to emit {AGENTS_CHANGED}");
    }
}

/// A progress callback for `archa-api` that forwards every report to the UI.
pub fn export_progress_sink(app: AppHandle) -> impl FnMut(ExportProgress) {
    move |progress| {
        if let Err(e) = app.emit(EXPORT_PROGRESS, &progress) {
            tracing::warn!(error = %e, "failed to emit {EXPORT_PROGRESS}");
        }
    }
}
