//! ArchaDev desktop shell. Thin by rule: wires `archa-api` to windows, commands and events.

// `#[tauri::command]` arguments (State, AppHandle, deserialised ids) must be taken by value.
#![allow(clippy::needless_pass_by_value)]

mod commands;
mod dialogs;
mod events;
mod notifications;
mod setup;
mod spike;
mod state;
mod updater;
mod windows;

/// Starts the app.
///
/// # Panics
/// Panics if Tauri fails to start (no recovery is possible).
pub fn run() {
    tracing_subscriber::fmt().init();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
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
            commands::export::cancel_export,
            commands::plugins::list_plugins,
            commands::plugins::install_plugin,
            commands::plugins::uninstall_plugin,
            commands::plugins::remove_background,
            commands::imaging::chroma_key_image,
            commands::imaging::process_image,
            commands::files::open_dialog,
            commands::files::save_dialog,
            commands::agent::run_agent,
            commands::agent::ipc_status,
            commands::browser::browser_status,
            commands::browser::browser_set_bounds,
            commands::browser::browser_navigate,
            commands::browser::browser_snapshot,
            updater::check_for_updates,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ArchaDev");
}
