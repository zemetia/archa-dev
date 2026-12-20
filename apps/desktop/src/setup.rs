use std::{error::Error, sync::Arc};

use archa_api::Api;
use archa_tauri_browser::TauriBrowser;
use tauri::{App, Manager};

use crate::{state::AppState, windows};

/// App start: open the shared database (the same file the CLI and MCP server use), inject the in-app browser and
/// register state.
pub fn init(app: &mut App) -> Result<(), Box<dyn Error>> {
    let browser = Arc::new(TauriBrowser::new(app.handle().clone()));
    let api = Api::open_default()?.with_browser(browser);
    app.manage(AppState { api: Arc::new(api) });
    windows::focus_main(app.handle());
    tracing::info!(data_dir = %Api::default_data_dir()?.display(), "archadev started");
    Ok(())
}
