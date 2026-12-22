use std::path::PathBuf;
use std::sync::PoisonError;

use tauri::{AppHandle, State};

use crate::dialogs;
use crate::state::AppState;

/// Native "open" dialog filtered to `.archa` files; `None` when the person cancels.
#[tauri::command]
pub async fn open_dialog(app: AppHandle) -> Option<String> {
    dialogs::pick_open_path(&app)
}

/// Native "save as" dialog; `None` when the person cancels.
#[tauri::command]
pub async fn save_dialog(app: AppHandle, suggested_name: String) -> Option<String> {
    dialogs::pick_save_path(&app, &suggested_name)
}

/// Native folder picker dialog; `None` when the person cancels.
/// Records the chosen folder in [`AppState::picked_dirs`] so `export_website` only writes to
/// folders the user actually selected.
#[tauri::command(async)]
#[allow(clippy::unnecessary_wraps)] // Tauri requires Result for async commands borrowing State
pub fn pick_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    title: String,
) -> Result<Option<String>, super::CommandError> {
    let Some(picked) = dialogs::pick_folder_path(&app, &title) else {
        return Ok(None);
    };
    let canon = std::fs::canonicalize(&picked).unwrap_or_else(|_| PathBuf::from(&picked));
    state
        .picked_dirs
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(canon);
    Ok(Some(picked))
}
