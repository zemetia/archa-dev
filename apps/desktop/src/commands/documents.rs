use archa_api::{Document, DocumentSummary, Id};
use tauri::{AppHandle, State};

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
    events::emit_document_changed(&app, doc.id.as_str());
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
