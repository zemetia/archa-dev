use archa_api::BrowserControl;
use archa_api::dto::BrowserStatus;
use archa_tauri_browser::{BrowserProfile, PanelBounds};
use base64::{Engine, engine::general_purpose::STANDARD};
use tauri::State;

use super::CommandError;
use crate::state::AppState;

/// Reports the in-app browser state: `available` once its webview exists.
#[tauri::command]
pub fn browser_status(state: State<'_, AppState>) -> BrowserStatus {
    BrowserStatus {
        available: state.panel.webview().is_some(),
        profile: BrowserProfile::DEFAULT_NAME.to_owned(),
    }
}

/// Puts the browser webview where the React panel is (logical px in the main window), creating it on first use;
/// `None` hides it. `async` on purpose: creating a webview must not happen on the UI thread inside a command.
#[tauri::command(async)]
pub fn browser_set_bounds(
    state: State<'_, AppState>,
    bounds: Option<PanelBounds>,
) -> Result<(), CommandError> {
    match bounds {
        Some(b) => state.panel.set_bounds(&b, "about:blank")?,
        None => state.panel.hide()?,
    }
    Ok(())
}

#[tauri::command(async)]
pub fn browser_navigate(state: State<'_, AppState>, url: String) -> Result<(), CommandError> {
    Ok(state.browser.navigate(&url)?)
}

/// PNG of the browser viewport as a `data:` URL, so the UI can show a still while an overlay hides the native view.
#[tauri::command(async)]
pub fn browser_snapshot(state: State<'_, AppState>) -> Result<String, CommandError> {
    let png = state.browser.screenshot(false)?;
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(png)))
}
