use std::path::Path;
use std::time::Instant;

use archa_api::ExportIntent;
use archa_api::{
    BundleSummary, ClipFrames, ExportOutcome, JobId, VideoExportRequest, VideoProbe, VideoProject,
    VideoSnapshot, VideoSummary,
};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, State};

use super::CommandError;
use crate::dialogs;
use crate::{events, notifications, state::AppState};

#[tauri::command]
pub fn video_list(state: State<'_, AppState>) -> Result<Vec<VideoSummary>, CommandError> {
    Ok(state.api.video_list()?)
}

#[tauri::command]
pub fn video_get(state: State<'_, AppState>, id: String) -> Result<VideoProject, CommandError> {
    Ok(state.api.video_get(&id)?)
}

#[tauri::command]
pub fn video_save(state: State<'_, AppState>, project: VideoProject) -> Result<(), CommandError> {
    Ok(state.api.video_save(&project)?)
}

/// The project plus the revision the studio saves against.
#[tauri::command]
pub fn video_snapshot(
    state: State<'_, AppState>,
    id: String,
) -> Result<VideoSnapshot, CommandError> {
    Ok(state.api.video_snapshot(&id)?)
}

/// A studio save: refused with code `conflict` when the project changed since `base_revision`.
#[tauri::command]
pub fn video_save_if(
    state: State<'_, AppState>,
    project: VideoProject,
    base_revision: String,
) -> Result<String, CommandError> {
    Ok(state.api.video_save_if(&project, &base_revision)?)
}

#[tauri::command]
pub fn video_new(state: State<'_, AppState>, name: String) -> Result<VideoProject, CommandError> {
    Ok(state.api.video_new(&name)?)
}

#[tauri::command]
pub fn video_rename(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> Result<(), CommandError> {
    Ok(state.api.video_rename(&id, &name)?)
}

#[tauri::command]
pub fn video_duplicate(
    state: State<'_, AppState>,
    id: String,
) -> Result<VideoProject, CommandError> {
    Ok(state.api.video_duplicate(&id)?)
}

/// Extracts the frames of a library video for the export (FFmpeg, cached); can take a few seconds.
#[tauri::command(async)]
pub fn video_clip_frames(
    state: State<'_, AppState>,
    asset_path: String,
    start: f64,
    fps: u32,
    count: u32,
    max_side: u32,
) -> Result<ClipFrames, CommandError> {
    Ok(state
        .api
        .video_clip_frames(&asset_path, start, fps, count, max_side)?)
}

/// "Export bundle": asks where to save, writes the `.archavideo`; `None` when the person cancels.
#[tauri::command]
pub async fn video_export_bundle(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    suggested_name: String,
) -> Result<Option<BundleSummary>, CommandError> {
    let Some(path) = dialogs::pick_bundle_save_path(&app, &suggested_name) else {
        return Ok(None);
    };
    Ok(Some(state.api.video_export_bundle(&id, Path::new(&path))?))
}

/// "Import bundle": asks for a `.archavideo`, imports it as a new project; `None` when the person cancels.
#[tauri::command]
pub async fn video_import_bundle(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<VideoProject>, CommandError> {
    let Some(path) = dialogs::pick_bundle_open_path(&app) else {
        return Ok(None);
    };
    Ok(Some(state.api.video_import_bundle(Path::new(&path))?))
}

/// Length and size of a library video.
#[tauri::command(async)]
pub fn video_probe(
    state: State<'_, AppState>,
    asset_path: String,
) -> Result<VideoProbe, CommandError> {
    Ok(state.api.video_probe(&asset_path)?)
}

/// One extracted frame as raw bytes.
#[tauri::command]
pub fn video_read_clip_frame(
    state: State<'_, AppState>,
    key: String,
    index: u32,
) -> Result<Response, CommandError> {
    Ok(Response::new(state.api.video_clip_frame(&key, index)?))
}

#[tauri::command]
pub fn video_remove(state: State<'_, AppState>, id: String) -> Result<(), CommandError> {
    Ok(state.api.video_remove(&id)?)
}

#[tauri::command]
pub fn video_set_active(state: State<'_, AppState>, id: Option<String>) {
    state.api.video_set_active(id);
}

/// An export the agent asked for (`video_export`); the studio takes it once and renders it.
#[tauri::command]
pub fn video_take_export(state: State<'_, AppState>, id: String) -> Option<ExportIntent> {
    state.api.video_take_export_intent(&id)
}

#[tauri::command]
pub fn video_import_asset(
    state: State<'_, AppState>,
    id: String,
    source_path: String,
) -> Result<String, CommandError> {
    Ok(state.api.video_import_asset(&id, Path::new(&source_path))?)
}

/// Picture bytes as a raw response (no JSON number array).
#[tauri::command]
pub fn video_read_asset(
    state: State<'_, AppState>,
    id: String,
    file: String,
) -> Result<Response, CommandError> {
    Ok(Response::new(state.api.video_read_asset(&id, &file)?))
}

#[tauri::command]
pub fn video_export_begin(
    state: State<'_, AppState>,
    request: VideoExportRequest,
) -> Result<JobId, CommandError> {
    // The file is written where the person chose (save dialog) or the agent's tool planned; let "Show in folder" use it.
    if let Some(dir) = Path::new(&request.path).parent() {
        let _ = std::fs::create_dir_all(dir);
        state.allow_dir(dir);
    }
    Ok(state.api.video_export_begin(&request)?)
}

/// One frame as the raw request body; the job id travels in the `x-job-id` header. Emits `export:progress`.
#[tauri::command]
pub fn video_export_frame(
    app: AppHandle,
    state: State<'_, AppState>,
    request: Request<'_>,
) -> Result<(), CommandError> {
    let (InvokeBody::Raw(bytes), Some(job)) = (request.body(), request.headers().get("x-job-id"))
    else {
        return Err(CommandError::new(
            "bad_request",
            "frame needs a raw body and an x-job-id header",
        ));
    };
    let job = JobId::parse(job.to_str().unwrap_or_default())
        .map_err(|e| CommandError::new("bad_request", e.to_string()))?;
    let mut on_progress = events::export_progress_sink(app);
    Ok(state
        .api
        .video_export_frame(&job, bytes, &mut on_progress)?)
}

#[tauri::command(async)]
pub fn video_export_finish(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: JobId,
    started_ms: Option<u64>,
) -> Result<ExportOutcome, CommandError> {
    let mut on_progress = events::export_progress_sink(app.clone());
    let started = Instant::now();
    let outcome = state.api.video_export_finish(&job_id, &mut on_progress)?;
    // The encode itself is short; the person waited for the frames too, which the UI reports in `started_ms`.
    let waited = started.elapsed() + std::time::Duration::from_millis(started_ms.unwrap_or(0));
    notifications::export_finished(&app, &outcome, waited);
    Ok(outcome)
}

/// Stops FFmpeg and removes the partial file (cancel or a failed render).
#[tauri::command]
pub fn video_export_abort(state: State<'_, AppState>, job_id: JobId) {
    state.api.video_export_abort(&job_id);
}
