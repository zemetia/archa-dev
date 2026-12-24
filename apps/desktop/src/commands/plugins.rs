use archa_api::{PluginStatus, RemoveBackgroundRequest, RemoveBackgroundResult};
use tauri::{AppHandle, State};

use super::CommandError;
use crate::{events, state::AppState};

#[tauri::command]
pub fn list_plugins(state: State<'_, AppState>) -> Result<Vec<PluginStatus>, CommandError> {
    Ok(state.api.list_plugins()?)
}

#[tauri::command(async)]
pub fn install_plugin(
    app: AppHandle,
    state: State<'_, AppState>,
    plugin_id: String,
    include_optional: bool,
) -> Result<PluginStatus, CommandError> {
    // The release base URL is fixed in the core; the webview cannot redirect downloads.
    let mut on_progress = events::plugin_progress_sink(app);
    Ok(state
        .api
        .install_plugin(&plugin_id, include_optional, &mut on_progress)?)
}

#[tauri::command]
pub fn uninstall_plugin(
    state: State<'_, AppState>,
    plugin_id: String,
) -> Result<bool, CommandError> {
    Ok(state.api.uninstall_plugin(&plugin_id)?)
}

#[tauri::command(async)]
pub fn remove_background(
    state: State<'_, AppState>,
    request: RemoveBackgroundRequest,
) -> Result<RemoveBackgroundResult, CommandError> {
    Ok(state.api.remove_background(&request)?)
}
