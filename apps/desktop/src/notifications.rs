use std::time::Duration;

use archa_api::ExportOutcome;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::windows;

/// An export at least this long notifies even when the window is in front.
const LONG_EXPORT: Duration = Duration::from_secs(10);

/// Whether an OS notification adds anything: only when the person is not looking at the app (main window not focused)
/// or the export took long enough that they probably looked away. The in-app toast covers the rest.
pub fn should_notify(main_window_focused: bool, elapsed: Duration) -> bool {
    !main_window_focused || elapsed >= LONG_EXPORT
}

/// OS notification when an export finishes (see [`should_notify`]).
pub fn export_finished(app: &AppHandle, outcome: &ExportOutcome, elapsed: Duration) {
    let focused = app
        .get_webview_window(windows::MAIN)
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false);
    if !should_notify(focused, elapsed) {
        return;
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_export_in_a_focused_window_stays_in_app() {
        assert!(!should_notify(true, Duration::from_secs(2)));
    }

    #[test]
    fn unfocused_window_always_notifies() {
        assert!(should_notify(false, Duration::from_millis(50)));
    }

    #[test]
    fn long_export_notifies_even_when_focused() {
        assert!(should_notify(true, Duration::from_secs(10)));
    }
}
