use archa_api::{
    AccountsOverview, AgentAccount, CreateAccountRequest, LoginState, UpdateAccountRequest,
};
use tauri::State;

use super::CommandError;
use crate::state::AppState;

#[tauri::command(async)]
pub fn accounts_overview(state: State<'_, AppState>) -> AccountsOverview {
    state.api.accounts_overview()
}

#[tauri::command]
pub fn accounts_create(
    state: State<'_, AppState>,
    request: CreateAccountRequest,
) -> Result<AgentAccount, CommandError> {
    Ok(state.api.accounts_create(&request)?)
}

#[tauri::command]
pub fn accounts_update(
    state: State<'_, AppState>,
    request: UpdateAccountRequest,
) -> Result<AgentAccount, CommandError> {
    Ok(state.api.accounts_update(&request)?)
}

#[tauri::command]
pub fn accounts_delete(state: State<'_, AppState>, id: String) -> Result<(), CommandError> {
    Ok(state.api.accounts_delete(&id)?)
}

#[tauri::command(async)]
pub fn accounts_capture_host(state: State<'_, AppState>) -> Result<AgentAccount, CommandError> {
    Ok(state.api.accounts_capture_host_agy()?)
}

#[tauri::command(async)]
pub fn accounts_use_on_host(state: State<'_, AppState>, id: String) -> Result<(), CommandError> {
    Ok(state.api.accounts_use_on_host(&id)?)
}

#[tauri::command(async)]
pub fn accounts_login_start(
    state: State<'_, AppState>,
    id: String,
    email: Option<String>,
) -> Result<LoginState, CommandError> {
    Ok(state.api.accounts_login_start(&id, email.as_deref())?)
}

#[tauri::command(async)]
pub fn accounts_login_code(
    state: State<'_, AppState>,
    id: String,
    code: String,
) -> Result<AgentAccount, CommandError> {
    Ok(state.api.accounts_login_code(&id, &code)?)
}

#[tauri::command]
pub fn accounts_login_cancel(state: State<'_, AppState>, id: String) {
    state.api.accounts_login_cancel(&id);
}

/// Opens an `https://` URL in the system default browser (used for OAuth sign-in links).
#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), CommandError> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://")
        || trimmed.len() > 4096
        || trimmed.chars().any(char::is_whitespace)
    {
        return Err(CommandError::new(
            "invalid_url",
            "Only valid https:// URLs can be opened",
        ));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", trimmed])
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| CommandError::new("open_failed", e.to_string()))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| CommandError::new("open_failed", e.to_string()))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| CommandError::new("open_failed", e.to_string()))?;
    }
    Ok(())
}
