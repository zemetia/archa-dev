//! Developer hook for the CDP spike: `ARCHA_CDP_SPIKE=<all|persist-set|persist-check>` runs the scripted scenarios
//! of `archa_tauri_browser::spike` against the live app, writes the report and exits. Unset: does nothing.

use std::path::PathBuf;

use archa_api::Api;
use archa_tauri_browser::BrowserProfile;
use archa_tauri_browser::spike::{self, Phase, SpikeConfig};
use tauri::AppHandle;

pub fn start_if_requested(app: &AppHandle) {
    let Ok(phase) = std::env::var("ARCHA_CDP_SPIKE") else {
        return;
    };
    let out_dir = std::env::var("ARCHA_CDP_SPIKE_OUT")
        .map_or_else(|_| PathBuf::from("cdp-spike-out"), PathBuf::from);
    let Ok(data_dir) = Api::default_data_dir() else {
        tracing::warn!("no data dir: spike not started");
        return;
    };
    let profile = BrowserProfile::in_app_data(&data_dir, BrowserProfile::DEFAULT_NAME);
    let Some(parsed) = Phase::parse(&phase) else {
        tracing::warn!(%phase, "unknown ARCHA_CDP_SPIKE value");
        return;
    };
    spike::spawn(
        app.clone(),
        SpikeConfig {
            out_dir,
            phase: parsed,
            profile,
        },
    );
}
