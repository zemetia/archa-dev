use tauri::{AppHandle, Manager};

/// Label of the main window in `tauri.conf.json`.
pub const MAIN: &str = "main";

pub fn focus_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(MAIN) {
        let _ = win.show();
        let _ = win.set_focus();
    }
}
