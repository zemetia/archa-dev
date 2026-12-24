use tauri::{AppHandle, Manager, Runtime};

/// Label of the main window in `tauri.conf.json`.
pub const MAIN: &str = "main";

pub fn focus_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window(MAIN) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}
