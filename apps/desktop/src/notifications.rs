use archa_api::ExportOutcome;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

/// OS notification when an export finishes, so people can leave the window while it runs.
pub fn export_finished(app: &AppHandle, outcome: &ExportOutcome) {
    let shown = app
        .notification()
        .builder()
        .title("Export finished")
        .body(outcome.path.clone())
        .show();
    if let Err(e) = shown {
        tracing::warn!(error = %e, "failed to show the export notification");
    }
}
