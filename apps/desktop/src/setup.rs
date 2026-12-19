use std::{error::Error, sync::Arc};

use archa_api::Api;
use tauri::{App, Manager};

use crate::{state::AppState, windows};

/// App start: open the database in the per-user data directory and register state.
pub fn init(app: &mut App) -> Result<(), Box<dyn Error>> {
    let dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    let api = Api::open(&dir.join("archa.db"))?;
    app.manage(AppState { api: Arc::new(api) });
    windows::focus_main(app.handle());
    tracing::info!(data_dir = %dir.display(), "archadev started");
    Ok(())
}
