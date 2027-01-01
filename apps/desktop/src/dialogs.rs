use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

/// Blocks until the person picks a `.archa` file (call from an `async` command, never the main thread).
pub fn pick_open_path(app: &AppHandle) -> Option<String> {
    let picked = app
        .dialog()
        .file()
        .add_filter("ArchaDev Document", &["archa"])
        .blocking_pick_file()?;
    let path = picked.into_path().ok()?;
    Some(path.display().to_string())
}

fn is_archa_name(name: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("archa"))
}

/// Blocks until the person picks a file name (call from an `async` command, never the main thread).
pub fn pick_save_path(app: &AppHandle, suggested_name: &str) -> Option<String> {
    let mut dialog = app.dialog().file().set_file_name(suggested_name);
    if is_archa_name(suggested_name) {
        dialog = dialog.add_filter("ArchaDev Document", &["archa"]);
    }
    let picked = dialog.blocking_save_file()?;
    let path = picked.into_path().ok()?;
    Some(path.display().to_string())
}

/// Blocks until the person picks a folder (call from an `async` command, never the main thread).
pub fn pick_folder_path(app: &AppHandle, title: &str) -> Option<String> {
    let picked = app
        .dialog()
        .file()
        .set_title(title)
        .blocking_pick_folder()?;
    let path = picked.into_path().ok()?;
    Some(path.display().to_string())
}
