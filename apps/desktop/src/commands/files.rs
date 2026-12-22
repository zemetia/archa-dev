use tauri::AppHandle;

use crate::dialogs;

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
#[tauri::command]
pub async fn pick_folder(app: AppHandle, title: String) -> Option<String> {
    dialogs::pick_folder_path(&app, &title)
}
