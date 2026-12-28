use archa_api::BrowserControl;
use archa_api::dto::{BrowserStatus, ImportCaptureOutcome, ImportCaptureRequest};
use archa_tauri_browser::url::address_to_url;
use archa_tauri_browser::{BrowserPanelState, BrowserProfile, PanelBounds};
use base64::{Engine, engine::general_purpose::STANDARD};
use tauri::{AppHandle, State};

use super::CommandError;
use crate::events;
use crate::state::AppState;

/// Reports the in-app browser state: `available` once its webview exists.
#[tauri::command]
pub fn browser_status(state: State<'_, AppState>) -> BrowserStatus {
    BrowserStatus {
        available: state.panel.webview().is_some(),
        profile: BrowserProfile::DEFAULT_NAME.to_owned(),
    }
}

/// Full tab/navigation state matching Electron v1.20.0's `BrowserState`.
#[tauri::command]
pub fn browser_get_state(state: State<'_, AppState>) -> BrowserPanelState {
    state.panel.state()
}

/// Puts the active browser webview where the React panel is (logical px in the main window), creating it on first use;
/// `None` hides it. `async` on purpose: creating a webview must not happen on the UI thread inside a command.
#[tauri::command(async)]
pub fn browser_set_bounds(
    app: AppHandle,
    state: State<'_, AppState>,
    bounds: Option<PanelBounds>,
) -> Result<(), CommandError> {
    match bounds {
        Some(b) => state.panel.set_bounds(&b, "about:blank")?,
        None => state.panel.hide()?,
    }
    state.browser.set_active_label(state.panel.active_label());
    events::emit_browser_state(&app, &state.panel.state());
    Ok(())
}

#[tauri::command(async)]
pub fn browser_navigate(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<(), CommandError> {
    let target = address_to_url(&url).map_err(archa_tauri_browser::BrowserError::Panel)?;
    state.browser.navigate(&target)?;
    state.panel.record_active_url(&target);
    state.panel.refresh_active_history(&state.browser);
    events::emit_browser_state(&app, &state.panel.state());
    Ok(())
}

/// Runs a browser UI action (`new`, `switch`, `close`, `navigate`, `back`, `forward`, `reload`, `stop`, `devtools`)
/// and emits the updated `browser:state`.
#[tauri::command(async)]
pub fn browser_ui(
    app: AppHandle,
    state: State<'_, AppState>,
    action: String,
    arg: Option<String>,
) -> Result<BrowserPanelState, CommandError> {
    let next = state
        .panel
        .ui_action(&action, arg.as_deref(), &state.browser)?;
    state.browser.set_active_label(state.panel.active_label());
    events::emit_browser_state(&app, &next);
    Ok(next)
}

/// Dispatches a trusted left-click at viewport CSS pixels via CDP.
#[tauri::command(async)]
pub fn browser_click_at(state: State<'_, AppState>, x: f64, y: f64) -> Result<(), CommandError> {
    Ok(state.browser.click_at(x, y)?)
}

/// Dispatches a trusted key press via CDP.
#[tauri::command(async)]
pub fn browser_press_key(state: State<'_, AppState>, key: String) -> Result<(), CommandError> {
    Ok(state.browser.press_key(&key)?)
}

/// Reads the live HTML source of the active browser tab via CDP.
#[tauri::command(async)]
pub fn browser_read_source(state: State<'_, AppState>) -> Result<String, CommandError> {
    Ok(state.browser.read_source()?)
}

/// PNG of the browser viewport as a `data:` URL, so the UI can show a still while an overlay hides the native view.
#[tauri::command(async)]
pub fn browser_snapshot(state: State<'_, AppState>) -> Result<String, CommandError> {
    let png = state.browser.screenshot(false)?;
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(png)))
}

/// Captures an `http(s)` web page via the in-app browser, sanitizes the HTML (no scripts executed on host),
/// and inserts frames, text, and images into the active or requested document.
#[tauri::command(async)]
pub fn import_capture_to_canvas(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ImportCaptureRequest,
) -> Result<ImportCaptureOutcome, CommandError> {
    let outcome = state.api.import_capture_url(&request)?;
    events::emit_document_changed(&app, outcome.doc_id.as_str());
    Ok(outcome)
}

/// Zoom/pinch settings WebView2 actually applies to the main UI webview (gesture diagnostics panel).
#[tauri::command(async)]
pub fn webview_zoom_settings(
    webview: tauri::Webview,
) -> Result<archa_tauri_browser::ZoomSettings, CommandError> {
    archa_tauri_browser::zoom_settings(&webview)
        .map_err(|e| CommandError::new("webview", e.to_string()))
}

/// Switches WebView2 zoom/pinch handling at run time (A/B switch in the gesture diagnostics panel).
#[tauri::command(async)]
pub fn set_webview_zoom_options(
    webview: tauri::Webview,
    options: archa_tauri_browser::ZoomOptions,
) -> Result<(), CommandError> {
    archa_tauri_browser::apply_zoom_options(&webview, options)
        .map_err(|e| CommandError::new("webview", e.to_string()))
}
