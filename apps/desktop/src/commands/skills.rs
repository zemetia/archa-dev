use archa_api::{AgentReadSkillResult, SkillContent, SkillsOverview};
use tauri::State;

use super::CommandError;
use crate::state::AppState;

#[tauri::command(async)]
pub fn skills_list(
    state: State<'_, AppState>,
    doc_id: Option<String>,
) -> Result<SkillsOverview, CommandError> {
    Ok(state.api.list_skills(doc_id.as_deref()))
}

#[tauri::command(async)]
pub fn skills_read(state: State<'_, AppState>, id: String) -> Result<SkillContent, CommandError> {
    Ok(state.api.read_skill(&id)?)
}

#[tauri::command(async)]
pub fn agent_read_skill(
    state: State<'_, AppState>,
    name: String,
    file: Option<String>,
) -> Result<AgentReadSkillResult, CommandError> {
    Ok(state.api.read_skill_file(&name, file.as_deref())?)
}
