//! Update checks. Stays a module of the shell until it grows (then it becomes its own crate under
//! `crates/tauri/`). Real updates will use `tauri-plugin-updater` with signed manifests.

use archa_api::dto::UpdateStatus;

use crate::commands::CommandError;

#[tauri::command]
#[allow(clippy::unnecessary_wraps)] // becomes fallible once the update server is queried
pub fn check_for_updates(app: tauri::AppHandle) -> Result<UpdateStatus, CommandError> {
    Ok(UpdateStatus {
        current_version: app.package_info().version.to_string(),
        available: None,
    })
}
