use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use archa_api::Api;
use archa_api::ipc::IpcServer;
use archa_tauri_browser::{BrowserPanel, TauriBrowser};
use tauri::Wry;

/// Managed state: the single `archa-api` instance every command uses, the local IPC server for `archa-mcp`, plus
/// the in-app browser (a webview, so it lives in the shell, not in `archa-api`).
pub struct AppState {
    pub api: Arc<Api>,
    pub panel: Arc<BrowserPanel<Wry>>,
    pub browser: Arc<TauriBrowser<Wry>>,
    pub ipc: Option<IpcServer>,
    /// Folders explicitly returned by the native `pick_folder` dialog in this session.
    /// `export_website` refuses arbitrary webview-supplied directories not in this set.
    pub picked_dirs: Mutex<HashSet<PathBuf>>,
}
