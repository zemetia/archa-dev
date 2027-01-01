//! ArchaDev desktop shell. Thin by rule: wires `archa-api` to windows, commands and events.

// `#[tauri::command]` arguments (State, AppHandle, deserialised ids) must be taken by value.
#![allow(clippy::needless_pass_by_value)]

mod commands;
mod dialogs;
mod events;
mod notifications;
mod setup;
mod single_instance;
#[cfg(feature = "cdp-spike")]
mod spike;
mod state;
mod updater;
mod windows;

/// Starts the app.
///
/// # Panics
/// Panics if Tauri fails to start (no recovery is possible).
// The `invoke_handler!` command list is one line per command and grows with the app.
#[allow(clippy::too_many_lines)]
pub fn run() {
    tracing_subscriber::fmt().init();
    tauri::Builder::default()
        // Single-instance MUST be registered first so a duplicate launch exits before setup runs.
        .plugin(single_instance::plugin())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(setup::init)
        .invoke_handler(tauri::generate_handler![
            commands::documents::list_documents,
            commands::documents::create_document,
            commands::documents::get_document,
            commands::documents::delete_document,
            commands::documents::open_document,
            commands::documents::save_document,
            commands::documents::get_state,
            commands::documents::list_project_files,
            commands::documents::read_asset,
            commands::documents::apply_ops,
            commands::documents::undo_document,
            commands::documents::redo_document,
            commands::documents::rename_document,
            commands::export::export_document,
            commands::export::export_website,
            commands::export::export_website_source,
            commands::export::cancel_export,
            commands::assets::asset_tree,
            commands::assets::asset_query,
            commands::assets::asset_mkdir,
            commands::assets::asset_rename,
            commands::assets::asset_move,
            commands::assets::asset_delete,
            commands::assets::asset_usage,
            commands::assets::asset_import,
            commands::assets::asset_read,
            commands::assets::asset_thumbnail,
            commands::assets::asset_abs_path,
            commands::assets::asset_pick_files,
            commands::video::video_list,
            commands::video::video_get,
            commands::video::video_save,
            commands::video::video_save_if,
            commands::video::video_snapshot,
            commands::video::video_new,
            commands::video::video_rename,
            commands::video::video_duplicate,
            commands::video::video_clip_frames,
            commands::video::video_probe,
            commands::video::video_export_bundle,
            commands::video::video_import_bundle,
            commands::video::video_read_clip_frame,
            commands::video::video_remove,
            commands::video::video_set_active,
            commands::video::video_take_export,
            commands::video::video_import_asset,
            commands::video::video_read_asset,
            commands::video::video_export_begin,
            commands::video::video_export_frame,
            commands::video::video_export_finish,
            commands::video::video_export_abort,
            commands::export::write_export_files,
            commands::export::website_preview_dir,
            commands::export::open_exported_html,
            commands::export::show_exported_in_folder,
            commands::plugins::list_plugins,
            commands::plugins::install_plugin,
            commands::plugins::uninstall_plugin,
            commands::plugins::remove_background,
            commands::imaging::chroma_key_image,
            commands::imaging::process_image,
            commands::files::open_dialog,
            commands::files::save_dialog,
            commands::files::pick_folder,
            commands::accounts::accounts_overview,
            commands::accounts::accounts_create,
            commands::accounts::accounts_update,
            commands::accounts::accounts_delete,
            commands::accounts::accounts_capture_host,
            commands::accounts::accounts_use_on_host,
            commands::accounts::accounts_login_start,
            commands::accounts::accounts_login_code,
            commands::accounts::accounts_login_cancel,
            commands::accounts::open_external_url,
            commands::files::open_project_window,
            commands::agent::run_agent,
            commands::agent::run_agent_cli,
            commands::agent::stop_agent_run,
            commands::agent::ipc_status,
            commands::agent::providers_overview,
            commands::agent::providers_set_key,
            commands::agent::providers_select,
            commands::agent::providers_models,
            commands::agent::providers_test,
            commands::agent::ai_complete,
            commands::agent::ai_generate_image,
            commands::agent::ai_decide,
            commands::agent::list_agent_adapters,
            commands::agent::probe_agent_adapters,
            commands::agent::agent_model_catalog,
            commands::agent::chat_list,
            commands::agent::chat_append,
            commands::agent::chat_delete_thread,
            commands::agent::memory_list,
            commands::agent::memory_remember,
            commands::agent::memory_forget,
            commands::agent::memory_recall,
            commands::agent::orchestra_delegate,
            commands::agent::orchestra_tell,
            commands::agent::orchestra_wait,
            commands::agent::orchestra_list,
            commands::skills::skills_list,
            commands::skills::skills_read,
            commands::skills::agent_read_skill,
            commands::glossary::glossary_search,
            commands::glossary::glossary_get,
            commands::glossary::glossary_list,
            commands::browser::browser_status,
            commands::browser::webview_zoom_settings,
            commands::browser::set_webview_zoom_options,
            commands::browser::browser_get_state,
            commands::browser::browser_set_bounds,
            commands::browser::browser_navigate,
            commands::browser::browser_ui,
            commands::browser::browser_click_at,
            commands::browser::browser_press_key,
            commands::browser::browser_read_source,
            commands::browser::browser_snapshot,
            commands::browser::import_capture_to_canvas,
            updater::check_for_updates,
            updater::get_update_state,
            updater::check_update_state,
            updater::reply_update_probe,
            updater::install_update,
            single_instance::take_pending_open_intents,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ArchaDev");
}
