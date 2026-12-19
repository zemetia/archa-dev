use archa_api::dto::AgentRunRequest;
use tauri::State;

use super::CommandError;
use crate::state::AppState;

#[tauri::command]
pub fn run_agent(
    state: State<'_, AppState>,
    request: AgentRunRequest,
) -> Result<String, CommandError> {
    Ok(state.api.run_agent(&request)?)
}
