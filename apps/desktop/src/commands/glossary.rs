use archa_api::{GlossaryEntry, GlossaryListResult, GlossarySummary};
use tauri::State;

use crate::state::AppState;

#[tauri::command(async)]
pub fn glossary_search(
    state: State<'_, AppState>,
    query: String,
    domain: Option<String>,
    category: Option<String>,
    limit: Option<usize>,
) -> Vec<GlossarySummary> {
    state
        .api
        .glossary_search(&query, domain.as_deref(), category.as_deref(), limit)
}

#[tauri::command(async)]
pub fn glossary_get(state: State<'_, AppState>, ids: Vec<String>) -> Vec<GlossaryEntry> {
    state.api.glossary_get(&ids)
}

#[tauri::command(async)]
pub fn glossary_list(state: State<'_, AppState>, domain: Option<String>) -> GlossaryListResult {
    state.api.glossary_list(domain.as_deref())
}
