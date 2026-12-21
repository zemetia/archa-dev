use archa_api::dto::AgentRunRequest;
use serde::Serialize;
use tauri::State;

use super::CommandError;
use crate::state::AppState;

/// Snapshot of the local IPC endpoint used by `archa-mcp` proxies.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcStatus {
    pub listening: bool,
    pub connected_agents: usize,
}

#[tauri::command]
pub fn run_agent(
    state: State<'_, AppState>,
    request: AgentRunRequest,
) -> Result<String, CommandError> {
    Ok(state.api.run_agent(&request)?)
}

#[tauri::command]
pub fn ipc_status(state: State<'_, AppState>) -> IpcStatus {
    match &state.ipc {
        Some(server) => IpcStatus {
            listening: true,
            connected_agents: server.connected_clients(),
        },
        None => IpcStatus {
            listening: false,
            connected_agents: 0,
        },
    }
}
