use std::path::Path;

use archa_api::dto::{DocumentState, OpenedDocument};
use archa_api::{Document, DocumentSummary, Id};
use tauri::{AppHandle, State, ipc::Response};

use super::CommandError;
use crate::{events, state::AppState};

#[tauri::command]
pub fn list_documents(state: State<'_, AppState>) -> Result<Vec<DocumentSummary>, CommandError> {
    Ok(state.api.list_documents()?)
}

#[tauri::command]
pub fn create_document(
    app: AppHandle,
    state: State<'_, AppState>,
    title: String,
) -> Result<Document, CommandError> {
    let doc = state.api.create_document(&title)?;
    events::emit_document_changed(&app, doc.id().as_str());
    Ok(doc)
}

#[tauri::command]
pub fn get_document(state: State<'_, AppState>, id: Id) -> Result<Document, CommandError> {
    Ok(state.api.get_document(&id)?)
}

#[tauri::command]
pub fn delete_document(
    app: AppHandle,
    state: State<'_, AppState>,
    id: Id,
) -> Result<bool, CommandError> {
    let removed = state.api.delete_document(&id)?;
    events::emit_document_changed(&app, id.as_str());
    Ok(removed)
}

#[tauri::command]
pub fn open_document(
    app: AppHandle,
    state: State<'_, AppState>,
    reference: String,
) -> Result<OpenedDocument, CommandError> {
    let opened = state.api.open_document(&reference)?;
    events::emit_document_changed(&app, opened.summary.id.as_str());
    Ok(opened)
}

#[tauri::command]
pub fn save_document(
    app: AppHandle,
    state: State<'_, AppState>,
    doc: Option<String>,
    path: Option<String>,
) -> Result<DocumentSummary, CommandError> {
    let saved = state.api.save_document(doc.as_deref(), path.as_deref())?;
    events::emit_document_changed(&app, saved.id.as_str());
    Ok(saved)
}

#[tauri::command]
pub fn get_state(
    state: State<'_, AppState>,
    doc: Option<String>,
) -> Result<DocumentState, CommandError> {
    Ok(state.api.get_state(doc.as_deref())?)
}

#[tauri::command]
pub fn list_project_files(state: State<'_, AppState>, folder: String) -> Vec<DocumentSummary> {
    state.api.list_project_files(Path::new(&folder))
}

#[tauri::command]
pub fn read_asset(
    state: State<'_, AppState>,
    doc: Id,
    src: String,
) -> Result<Response, CommandError> {
    Ok(Response::new(state.api.read_asset(&doc, &src)?))
}
