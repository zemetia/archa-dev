use std::{error::Error, sync::Arc};

use archa_api::Api;
use archa_api::ipc::IpcServer;
use archa_tauri_browser::{BrowserPanel, BrowserProfile, TauriBrowser};
use tauri::{App, Manager};

#[cfg(feature = "cdp-spike")]
use crate::spike;
use crate::{
    events,
    single_instance::{OpenIntentBuffer, enqueue_startup_intent},
    state::AppState,
    updater, windows,
};

/// App start: open the shared database (the same file the CLI and MCP server use), inject the in-app browser,
/// start the local IPC endpoint for `archa-mcp`, and register state.
pub fn init(app: &mut App) -> Result<(), Box<dyn Error>> {
    Api::cleanup_orphan_mcp_configs();
    let data_dir = Api::default_data_dir()?;
    let browser = Arc::new(TauriBrowser::new(app.handle().clone()));
    let mut api = Api::open_default()?.with_browser(browser.clone());
    if let Ok(resource_dir) = app.path().resource_dir() {
        let bundled = resource_dir.join("skills");
        if bundled.is_dir() {
            api = api.with_builtin_skills_dir(bundled);
        }
    }
    let api = Arc::new(api);
    let app_handle = app.handle().clone();
    let app_handle_clients = app.handle().clone();
    let ipc = match IpcServer::start_in_dir_with_notifiers(
        api.clone(),
        &data_dir,
        move |id, origin| match id.strip_prefix("video:") {
            Some(video_id) => events::emit_video_changed(&app_handle, video_id),
            None => events::emit_document_changed_by(&app_handle, id, origin),
        },
        move |count| {
            events::emit_agents_changed(&app_handle_clients, count);
        },
    ) {
        Ok(server) => {
            tracing::info!(
                endpoint = %server.endpoint(),
                acl_verified = server.acl_verified(),
                "local IPC listening"
            );
            Some(server)
        }
        Err(e) => {
            tracing::warn!(error = %e, "failed to start local IPC endpoint");
            None
        }
    };
    // The in-app browser keeps its own profile (cookies, logins) under the shared data dir, apart from the UI webview.
    let profile = BrowserProfile::in_app_data(&data_dir, BrowserProfile::DEFAULT_NAME);
    let panel = Arc::new(BrowserPanel::new(app.handle().clone(), profile));
    panel.bind_self();
    let app_handle_browser = app.handle().clone();
    panel.set_on_state_change(Arc::new(move |st| {
        events::emit_browser_state(&app_handle_browser, st);
    }));
    let browser_for_nav = browser.clone();
    panel.set_on_navigation_start(Arc::new(move |tab_label| {
        browser_for_nav.clear_refs_for_label(tab_label);
    }));
    let browser_for_active = browser.clone();
    panel.set_on_active_change(Arc::new(move |active_label| {
        browser_for_active.set_active_label(active_label);
    }));
    browser.set_panel_host(
        Arc::downgrade(&panel) as std::sync::Weak<dyn archa_tauri_browser::BrowserPanelHost>
    );
    browser.set_downloads_dir(data_dir.join("downloads"));
    app.manage(AppState {
        api,
        panel,
        browser,
        ipc,
        picked_dirs: std::sync::Mutex::default(),
    });
    app.manage(OpenIntentBuffer::default());
    // The general window is not in `tauri.conf.json`: a `--project` / `--file` launch shows only its project window.
    let first_window = enqueue_startup_intent(app.handle());
    updater::init(app);
    if first_window == windows::StartupWindow::General {
        windows::ensure_main(app.handle())?;
        windows::focus_main(app.handle());
    }
    #[cfg(feature = "cdp-spike")]
    spike::start_if_requested(app.handle());
    tracing::info!(data_dir = %data_dir.display(), "archadev started");
    Ok(())
}
