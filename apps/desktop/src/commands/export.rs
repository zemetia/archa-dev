use std::path::Path;
use std::time::Instant;

use archa_api::dto::{ExportDocumentRequest, ExportWebsiteRequest};
use archa_api::{ExportFileInput, ExportOutcome, JobId, WebsiteSourceRequest, WebsiteWriteOutcome};
use tauri::{AppHandle, State};

use super::CommandError;
use crate::{events, notifications, state::AppState};

/// Renders and writes the file itself (no bytes cross the IPC), emitting `export:progress` while it runs.
/// `async` so the export runs off the main thread and `cancel_export` can arrive meanwhile.
#[tauri::command(async)]
pub fn export_document(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ExportDocumentRequest,
) -> Result<ExportOutcome, CommandError> {
    let mut on_progress = events::export_progress_sink(app.clone());
    let started = Instant::now();
    let outcome = state
        .api
        .export_document_to_file(&request, &mut on_progress)?;
    notifications::export_finished(&app, &outcome, started.elapsed());
    Ok(outcome)
}

/// Exports frames as a static responsive website directory (and optional `.zip`), emitting `export:progress`.
/// Refuses arbitrary paths not returned by the native `pick_folder` dialog in this session.
#[tauri::command(async)]
pub fn export_website(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ExportWebsiteRequest,
) -> Result<WebsiteWriteOutcome, CommandError> {
    if !state.dir_allowed(Path::new(&request.dir)) {
        return Err(archa_api::ToolError::BadInput {
            tool: "export_website",
            reason: "export folder must be selected through the folder picker dialog".to_owned(),
        }
        .into());
    }
    let mut on_progress = events::export_progress_sink(app);
    Ok(state
        .api
        .export_website_to_dir(&request, &mut on_progress)?)
}

/// Writes a website the UI generated with the v1 exporter (files, pictures to copy, fonts to fetch) into
/// `request.dir`. The site folder (or the folder holding it) must come from the folder picker or the preview.
#[tauri::command(async)]
pub fn export_website_source(
    app: AppHandle,
    state: State<'_, AppState>,
    request: WebsiteSourceRequest,
) -> Result<WebsiteWriteOutcome, CommandError> {
    let dir = Path::new(&request.dir);
    let parent_ok = dir.parent().is_some_and(|p| state.dir_allowed(p));
    if !(state.dir_allowed(dir) || parent_ok) {
        return Err(CommandError::new(
            "dir_not_chosen",
            "export folder must be chosen through the folder picker dialog",
        ));
    }
    let mut on_progress = events::export_progress_sink(app);
    Ok(state
        .api
        .export_website_source(&request, &mut on_progress)?)
}

/// Returns whether a job with that id was running.
#[tauri::command]
pub fn cancel_export(state: State<'_, AppState>, job_id: JobId) -> bool {
    state.api.cancel_export(&job_id)
}

/// Writes generated export files (HTML, CSS, assets) inside `dir`, which must be a folder the person
/// chose: the parent of a save dialog result or a picked folder. Returns the paths written.
#[tauri::command(async)]
pub fn write_export_files(
    state: State<'_, AppState>,
    dir: String,
    files: Vec<ExportFileInput>,
) -> Result<Vec<String>, CommandError> {
    if !state.dir_allowed(Path::new(&dir)) {
        return Err(CommandError::new(
            "dir_not_chosen",
            "export folder must be chosen through a dialog",
        ));
    }
    Ok(state.api.write_export_files(Path::new(&dir), &files)?)
}

/// A scratch folder for the website preview (`<temp>/archadev-preview/<name>`), allowed for export.
#[tauri::command]
pub fn website_preview_dir(
    state: State<'_, AppState>,
    name: String,
) -> Result<String, CommandError> {
    let root = std::env::temp_dir().join("archadev-preview");
    std::fs::create_dir_all(&root).map_err(|e| CommandError::new("io", e.to_string()))?;
    state.allow_dir(&root);
    Ok(root
        .join(archa_api::website_slug(&name))
        .display()
        .to_string())
}

/// Opens an exported `.html` file in the default browser; only files inside a folder the person chose.
#[tauri::command]
pub fn open_exported_html(state: State<'_, AppState>, path: String) -> Result<(), CommandError> {
    let file =
        std::fs::canonicalize(&path).map_err(|e| CommandError::new("not_found", e.to_string()))?;
    let is_html = file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("html"));
    let inside = file.ancestors().skip(1).any(|dir| state.dir_allowed(dir));
    if !is_html || !inside {
        return Err(CommandError::new(
            "not_allowed",
            "only exported .html files can be opened",
        ));
    }
    open_with_system(&file)
}

/// Shows an exported file in the system file manager; only files inside a folder the person chose.
#[tauri::command]
pub fn show_exported_in_folder(
    state: State<'_, AppState>,
    path: String,
) -> Result<(), CommandError> {
    let file =
        std::fs::canonicalize(&path).map_err(|e| CommandError::new("not_found", e.to_string()))?;
    if !file.ancestors().skip(1).any(|dir| state.dir_allowed(dir)) {
        return Err(CommandError::new(
            "not_allowed",
            "only exported files can be shown",
        ));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // `explorer /select,<path>` needs the path glued to the switch in one argument.
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", file.display()))
            .spawn()
            .map_err(|e| CommandError::new("open_failed", e.to_string()))?;
    }
    #[cfg(not(windows))]
    open_with_system(file.parent().unwrap_or(&file))?;
    Ok(())
}

fn open_with_system(file: &Path) -> Result<(), CommandError> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("rundll32.exe")
            .arg("url.dll,FileProtocolHandler")
            .arg(file)
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| CommandError::new("open_failed", e.to_string()))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(file)
            .spawn()
            .map_err(|e| CommandError::new("open_failed", e.to_string()))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(file)
            .spawn()
            .map_err(|e| CommandError::new("open_failed", e.to_string()))?;
    }
    Ok(())
}
