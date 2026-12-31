use std::path::PathBuf;
use std::sync::PoisonError;

use tauri::{AppHandle, State};

use super::CommandError;
use crate::dialogs;
use crate::state::AppState;

/// Native "open" dialog filtered to `.archa` files; `None` when the person cancels.
#[tauri::command]
pub async fn open_dialog(app: AppHandle) -> Option<String> {
    dialogs::pick_open_path(&app)
}

/// Native "save as" dialog; `None` when the person cancels.
#[tauri::command]
pub async fn save_dialog(
    app: AppHandle,
    state: State<'_, AppState>,
    suggested_name: String,
) -> Result<Option<String>, CommandError> {
    let picked = dialogs::pick_save_path(&app, &suggested_name);
    // Exports that write several files (HTML + CSS + assets) may use the chosen file's folder.
    if let Some(parent) = picked
        .as_deref()
        .and_then(|p| std::path::Path::new(p).parent())
    {
        state.allow_dir(parent);
    }
    Ok(picked)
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

/// Opens (or focuses) the window of a project folder; returns the project root.
#[tauri::command(async)]
pub fn open_project_window(app: AppHandle, path: String) -> Result<String, CommandError> {
    let root = crate::single_instance::project_root_of(&path)
        .ok_or_else(|| CommandError::new("not_a_folder", "Not an existing folder"))?;
    crate::windows::open_project(&app, &root)
        .map_err(|e| CommandError::new("window_failed", e.to_string()))?;
    Ok(root)
}
