use std::{error::Error, sync::Arc};

use archa_api::Api;
use archa_tauri_browser::{BrowserPanel, BrowserProfile, TauriBrowser};
use tauri::{App, Manager};

use crate::{spike, state::AppState, windows};

/// App start: open the shared database (the same file the CLI and MCP server use), inject the in-app browser and
/// register state.
pub fn init(app: &mut App) -> Result<(), Box<dyn Error>> {
    let browser = Arc::new(TauriBrowser::new(app.handle().clone()));
    let api = Api::open_default()?.with_browser(browser.clone());
    // The in-app browser keeps its own profile (cookies, logins) under the shared data dir, apart from the UI webview.
    let profile =
        BrowserProfile::in_app_data(&Api::default_data_dir()?, BrowserProfile::DEFAULT_NAME);
    app.manage(AppState {
        api: Arc::new(api),
        panel: BrowserPanel::new(app.handle().clone(), profile),
        browser,
    });
    windows::focus_main(app.handle());
    spike::start_if_requested(app.handle());
    tracing::info!(data_dir = %Api::default_data_dir()?.display(), "archadev started");
    Ok(())
}
