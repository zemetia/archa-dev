use std::path::Path;

use archa_api::{AssetEntry, AssetOrigin, AssetQuery, AssetUse, FolderNode};
use tauri::ipc::Response;
use tauri::{AppHandle, State};

use super::CommandError;
use crate::{dialogs, events, state::AppState};

#[tauri::command]
pub fn asset_tree(state: State<'_, AppState>) -> Result<FolderNode, CommandError> {
    Ok(state.api.asset_tree()?)
}

#[tauri::command]
pub fn asset_query(
    state: State<'_, AppState>,
    query: AssetQuery,
) -> Result<Vec<AssetEntry>, CommandError> {
    Ok(state.api.asset_query(&query)?)
}

#[tauri::command]
pub fn asset_mkdir(state: State<'_, AppState>, path: String) -> Result<(), CommandError> {
    Ok(state.api.asset_mkdir(&path)?)
}

#[tauri::command]
pub fn asset_rename(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    new_name: String,
) -> Result<String, CommandError> {
    let moved = state.api.asset_rename(&path, &new_name)?;
    events::emit_relinked(&app, &moved.videos, state.api.video_active().as_deref());
    Ok(moved.path)
}

#[tauri::command]
pub fn asset_move(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    dest_folder: String,
) -> Result<String, CommandError> {
    let moved = state.api.asset_move(&path, &dest_folder)?;
    events::emit_relinked(&app, &moved.videos, state.api.video_active().as_deref());
    Ok(moved.path)
}

#[tauri::command]
pub fn asset_delete(state: State<'_, AppState>, path: String) -> Result<usize, CommandError> {
    Ok(state.api.asset_delete(&path)?)
}

#[tauri::command]
pub fn asset_usage(
    state: State<'_, AppState>,
    path: String,
) -> Result<Vec<AssetUse>, CommandError> {
    Ok(state.api.asset_usage(&path)?)
}

#[tauri::command]
pub fn asset_import(
    state: State<'_, AppState>,
    source_path: String,
    folder: Option<String>,
) -> Result<AssetEntry, CommandError> {
    let origin = AssetOrigin::Imported;
    Ok(state
        .api
        .asset_import(Path::new(&source_path), folder.as_deref(), None, origin)?)
}

/// File bytes as a raw response (previews; capped in the API).
#[tauri::command]
pub fn asset_read(state: State<'_, AppState>, path: String) -> Result<Response, CommandError> {
    Ok(Response::new(
        state.api.asset_read(&path, 64 * 1024 * 1024)?,
    ))
}

#[tauri::command]
pub fn asset_thumbnail(state: State<'_, AppState>, path: String) -> Result<Response, CommandError> {
    Ok(Response::new(state.api.asset_thumbnail(&path)?))
}

/// Absolute path of a library file, so the UI can "show in folder" or copy it.
#[tauri::command]
pub fn asset_abs_path(state: State<'_, AppState>, path: String) -> Result<String, CommandError> {
    let abs = state.api.asset_abs_path(&path)?;
    state.allow_dir(abs.parent().unwrap_or(&abs));
    Ok(abs.display().to_string())
}

/// Native multi-file picker for "Import"; empty when the person cancels.
#[tauri::command]
pub async fn asset_pick_files(app: AppHandle) -> Vec<String> {
    dialogs::pick_files(&app)
}
