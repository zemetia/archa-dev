/// Every command the UI may call. Keep in sync with `generate_handler!` in `src/lib.rs`, and list a command's
/// `allow-<name-with-dashes>` permission in the capability of each window that needs it (`capabilities/*.json`).
/// A command missing here is denied for every window.
const COMMANDS: &[&str] = &[
    "list_documents",
    "create_document",
    "get_document",
    "delete_document",
    "open_document",
    "save_document",
    "get_state",
    "list_project_files",
    "read_asset",
    "apply_ops",
    "undo_document",
    "redo_document",
    "rename_document",
    "export_document",
    "cancel_export",
    "list_plugins",
    "install_plugin",
    "uninstall_plugin",
    "remove_background",
    "open_dialog",
    "save_dialog",
    "run_agent",
    "ipc_status",
    "browser_status",
    "browser_set_bounds",
    "browser_navigate",
    "browser_snapshot",
    "check_for_updates",
];

fn main() {
    let app = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(app))
        .expect("failed to run tauri-build");
}
