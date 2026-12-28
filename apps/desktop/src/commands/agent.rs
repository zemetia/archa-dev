use archa_api::dto::AgentRunRequest;
use archa_api::{
    AdapterInfo, AgentCliRequest, Capability, ChatMessage, ChatRequest, CliRunOutcome,
    DecisionRequest, DecisionResponse, DelegateRequest, ImageRequest, ImageResponse, LlmResponse,
    MemoryEntry, ModelCatalog, OrchestraWorker, ProviderModelsResult, ProviderTestResult,
    ProvidersOverview, TellWorkerResult, WaitWorkersResult,
};
use serde::Serialize;
use tauri::{AppHandle, State};

use super::CommandError;
use crate::events;
use crate::state::AppState;

/// Snapshot of the local IPC endpoint used by `archa-mcp` proxies.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcStatus {
    pub listening: bool,
    pub connected_agents: usize,
}

#[tauri::command(async)]
pub fn run_agent(
    state: State<'_, AppState>,
    request: AgentRunRequest,
) -> Result<String, CommandError> {
    Ok(state.api.run_agent(&request)?)
}

#[tauri::command(async)]
pub fn run_agent_cli(
    app: AppHandle,
    state: State<'_, AppState>,
    request: AgentCliRequest,
) -> Result<CliRunOutcome, CommandError> {
    let run_id = request.run_id.clone();
    Ok(state.api.run_agent_cli(&request, |ev| {
        events::emit_agent_event(&app, run_id.as_deref(), ev);
    })?)
}

/// Stops one agent run by id (its whole process tree). `false`: it was not running.
#[tauri::command]
pub fn stop_agent_run(state: State<'_, AppState>, run_id: String) -> bool {
    state.api.stop_agent_run(&run_id)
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

#[tauri::command]
pub fn providers_overview(state: State<'_, AppState>) -> ProvidersOverview {
    state.api.providers_overview()
}

#[tauri::command(async)]
pub fn providers_set_key(
    state: State<'_, AppState>,
    provider: String,
    key: Option<String>,
) -> Result<ProvidersOverview, CommandError> {
    Ok(state.api.providers_set_key(&provider, key.as_deref())?)
}

#[tauri::command]
pub fn providers_select(
    state: State<'_, AppState>,
    capability: Capability,
    provider: Option<String>,
    model: Option<String>,
) -> Result<ProvidersOverview, CommandError> {
    Ok(state
        .api
        .providers_select(capability, provider.as_deref(), model.as_deref())?)
}

#[tauri::command(async)]
pub fn providers_models(
    state: State<'_, AppState>,
    provider: String,
    capability: Capability,
    refresh: Option<bool>,
) -> Result<ProviderModelsResult, CommandError> {
    Ok(state
        .api
        .providers_models(&provider, capability, refresh.unwrap_or(false))?)
}

#[tauri::command(async)]
pub fn providers_test(
    state: State<'_, AppState>,
    provider: String,
    key: Option<String>,
    capability: Option<Capability>,
    model: Option<String>,
) -> ProviderTestResult {
    state
        .api
        .providers_test(&provider, key.as_deref(), capability, model.as_deref())
}

#[tauri::command(async)]
pub fn ai_complete(
    state: State<'_, AppState>,
    request: ChatRequest,
) -> Result<LlmResponse, CommandError> {
    Ok(state.api.ai_complete(&request)?)
}

#[tauri::command(async)]
pub fn ai_generate_image(
    state: State<'_, AppState>,
    request: ImageRequest,
) -> Result<ImageResponse, CommandError> {
    Ok(state.api.ai_generate_image(&request)?)
}

#[tauri::command(async)]
pub fn ai_decide(
    state: State<'_, AppState>,
    request: DecisionRequest,
) -> Result<DecisionResponse, CommandError> {
    Ok(state.api.ai_decide(&request)?)
}

#[tauri::command]
pub fn list_agent_adapters(state: State<'_, AppState>) -> Vec<AdapterInfo> {
    state.api.list_agent_adapters()
}

// `async`: runs `--version` on every CLI, which may take seconds; never on the main thread.
#[tauri::command(async)]
pub fn probe_agent_adapters(state: State<'_, AppState>) -> Vec<AdapterInfo> {
    state.api.probe_agent_adapters()
}

#[tauri::command(async)]
pub fn agent_model_catalog(
    state: State<'_, AppState>,
    agent_id: String,
    refresh: Option<bool>,
) -> Result<ModelCatalog, CommandError> {
    Ok(state
        .api
        .agent_model_catalog(&agent_id, refresh.unwrap_or(false))?)
}

#[tauri::command]
pub fn chat_list(state: State<'_, AppState>, doc_id: String) -> Vec<ChatMessage> {
    state.api.chat_list(&doc_id)
}

#[tauri::command]
pub fn chat_append(
    state: State<'_, AppState>,
    doc_id: String,
    message: ChatMessage,
) -> Result<(), CommandError> {
    Ok(state.api.chat_append(&doc_id, message)?)
}

#[tauri::command]
pub fn chat_delete_thread(state: State<'_, AppState>, doc_id: String, thread_id: String) {
    state.api.chat_delete_thread(&doc_id, &thread_id);
}

#[tauri::command]
pub fn memory_list(state: State<'_, AppState>, scope: Option<String>) -> Vec<MemoryEntry> {
    state.api.memory_list(scope.as_deref())
}

#[tauri::command]
pub fn memory_remember(
    state: State<'_, AppState>,
    key: String,
    text: String,
    scope: Option<String>,
) -> Result<MemoryEntry, CommandError> {
    Ok(state.api.memory_remember(&key, &text, scope.as_deref())?)
}

#[tauri::command]
pub fn memory_forget(state: State<'_, AppState>, key: String) -> Result<bool, CommandError> {
    Ok(state.api.memory_forget(&key)?)
}

#[tauri::command]
pub fn memory_recall(
    state: State<'_, AppState>,
    query: Option<String>,
    scope: Option<String>,
) -> Vec<MemoryEntry> {
    state.api.memory_recall(query.as_deref(), scope.as_deref())
}

#[tauri::command]
pub fn orchestra_delegate(
    state: State<'_, AppState>,
    request: DelegateRequest,
) -> Result<OrchestraWorker, CommandError> {
    Ok(state.api.orchestra_delegate(request)?)
}

#[tauri::command]
pub fn orchestra_tell(
    state: State<'_, AppState>,
    worker: String,
    message: String,
) -> Result<TellWorkerResult, CommandError> {
    Ok(state.api.orchestra_tell(&worker, &message)?)
}

#[tauri::command(async)]
pub fn orchestra_wait(
    state: State<'_, AppState>,
    workers: Option<Vec<String>>,
    timeout_sec: Option<u64>,
) -> WaitWorkersResult {
    let timeout = timeout_sec.map(|s| std::time::Duration::from_secs(s.clamp(5, 600)));
    state
        .api
        .orchestra_wait_blocking(workers.as_deref(), timeout)
}

#[tauri::command]
pub fn orchestra_list(
    state: State<'_, AppState>,
    parent_thread_id: Option<String>,
) -> Vec<OrchestraWorker> {
    state.api.orchestra_list(parent_thread_id.as_deref())
}
