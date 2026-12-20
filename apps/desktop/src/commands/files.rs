use tauri::AppHandle;

use crate::dialogs;

/// Native "save as" dialog; `None` when the person cancels.
#[tauri::command]
pub async fn save_dialog(app: AppHandle, suggested_name: String) -> Option<String> {
    dialogs::pick_save_path(&app, &suggested_name)
}
