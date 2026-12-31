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

impl AppState {
    /// Remembers a folder the person chose in a native dialog (or a folder we made for them).
    pub fn allow_dir(&self, dir: &std::path::Path) {
        let canon = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        self.picked_dirs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(canon);
    }

    /// True when `dir` is a folder the person chose (see [`AppState::allow_dir`]).
    pub fn dir_allowed(&self, dir: &std::path::Path) -> bool {
        let canon = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        self.picked_dirs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains(&canon)
    }
}
