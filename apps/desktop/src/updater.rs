//! Auto-updater backed by `tauri-plugin-updater` and GitHub Releases (`latest.json`).
//!
//! Mirrors Electron 1.20.0's `apps/desktop/src/main/updater.ts` state machine:
//! - Background check starts after [`FIRST_CHECK_DELAY`] (30s) and repeats every [`CHECK_INTERVAL`] (4h).
//! - Background failures are logged quietly; only manual checks surface an `error` state in the UI.
//! - Downloaded installers are signature-verified by `tauri-plugin-updater` (minisign) using
//!   `plugins.updater.pubkey` in `tauri.conf.json`. When no public key is configured (or in dev builds
//!   or when `ARCHA_DISABLE_UPDATES=1`), updates stay `disabled`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use archa_api::dto::UpdateStatus;
use serde::Serialize;
use tauri::{App, AppHandle, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::commands::CommandError;
use crate::{events, windows};

/// Delay before the first background update check after launch.
pub const FIRST_CHECK_DELAY: Duration = Duration::from_secs(30);
/// Interval between subsequent background update checks.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(4 * 60 * 60);
const MAX_NOTES_LEN: usize = 6000;

/// Status values matching `updateStateSchema` in `packages/legacy/protocol/src/update.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdatePhase {
    Disabled,
    Idle,
    Checking,
    UpToDate,
    Downloading,
    Ready,
    Error,
}

/// Snapshot emitted on `update:state` and returned by `get_update_state` / `check_update_state`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatePayload {
    pub status: UpdatePhase,
    pub current_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Reply shape matching Electron's `InstallReply`.
#[derive(Clone, Debug, Serialize)]
pub struct InstallReply {
    pub installed: bool,
    pub blocked: Vec<serde_json::Value>,
}

struct PendingUpdate {
    update: Update,
    bytes: Vec<u8>,
}

struct Inner {
    state: UpdateStatePayload,
    pending: Option<PendingUpdate>,
    announced_version: Option<String>,
    in_flight: bool,
}

/// Managed Tauri state for the updater.
#[derive(Clone)]
pub struct UpdaterState {
    inner: Arc<Mutex<Inner>>,
}

impl UpdaterState {
    fn new(current_version: String, disabled_reason: Option<String>) -> Self {
        let state = match disabled_reason {
            Some(reason) => UpdateStatePayload {
                status: UpdatePhase::Disabled,
                current_version,
                version: None,
                percent: None,
                notes: None,
                checked_at: None,
                error: None,
                reason: Some(reason),
            },
            None => UpdateStatePayload {
                status: UpdatePhase::Idle,
                current_version,
                version: None,
                percent: None,
                notes: None,
                checked_at: None,
                error: None,
                reason: None,
            },
        };
        Self {
            inner: Arc::new(Mutex::new(Inner {
                state,
                pending: None,
                announced_version: None,
                in_flight: false,
            })),
        }
    }

    pub fn snapshot(&self) -> UpdateStatePayload {
        self.inner
            .lock()
            .expect("updater state lock poisoned")
            .state
            .clone()
    }

    fn update_and_emit(&self, app: &AppHandle, f: impl FnOnce(&mut Inner)) -> UpdateStatePayload {
        let snapshot = {
            let mut inner = self.inner.lock().expect("updater state lock poisoned");
            f(&mut inner);
            inner.state.clone()
        };
        events::emit_update_state(app, &snapshot);
        snapshot
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Returns why auto-updates are disabled, or `None` when active.
pub fn disabled_reason(
    is_debug: bool,
    env_disabled: bool,
    has_pubkey: bool,
) -> Option<&'static str> {
    if is_debug {
        return Some("Updates are off in development builds.");
    }
    if env_disabled {
        return Some("Updates are turned off by ARCHA_DISABLE_UPDATES.");
    }
    if !has_pubkey {
        return Some("Updates are not configured in this build (missing signing public key).");
    }
    None
}

/// Checks whether `plugins.updater.pubkey` in `tauri.conf.json` is non-empty.
fn has_configured_pubkey(app: &AppHandle) -> bool {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|v| v.get("pubkey"))
        .and_then(serde_json::Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
}

/// Initializes updater state and schedules the startup + periodic background checks.
pub fn init(app: &mut App) {
    let handle = app.handle();
    let current_version = handle.package_info().version.to_string();
    let env_disabled = std::env::var("ARCHA_DISABLE_UPDATES").is_ok_and(|v| v == "1");
    let has_pubkey = has_configured_pubkey(handle);
    let reason =
        disabled_reason(cfg!(debug_assertions), env_disabled, has_pubkey).map(str::to_owned);
    let is_disabled = reason.is_some();

    if let Some(ref r) = reason {
        tracing::info!(reason = %r, "auto-updater disabled");
    }

    let state = UpdaterState::new(current_version, reason);
    app.manage(state.clone());

    if !is_disabled {
        let app_handle = handle.clone();
        std::thread::Builder::new()
            .name("archadev-updater-scheduler".into())
            .spawn(move || {
                std::thread::sleep(FIRST_CHECK_DELAY);
                loop {
                    let h = app_handle.clone();
                    let s = state.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = run_check(&h, &s, false).await;
                    });
                    std::thread::sleep(CHECK_INTERVAL);
                }
            })
            .ok();
    }
}

/// Turns raw network/updater errors into short UI messages; full errors stay in tracing logs.
pub fn friendly_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    // Checked first: a signature failure must never be masked as a network error.
    if lower.contains("signature") || lower.contains("minisign") || lower.contains("invalid sig") {
        return "Update signature verification failed. The download was discarded.".to_owned();
    }
    if [
        "enotfound",
        "enetunreach",
        "econnrefused",
        "etimedout",
        "econnreset",
        "dns",
        "offline",
        "failed to connect",
        "connection",
        "timeout",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
    {
        return "Could not reach GitHub. Check your internet connection.".to_owned();
    }
    if lower.contains("403") || lower.contains("429") || lower.contains("rate limit") {
        return "GitHub is limiting requests right now. Try again in a few minutes.".to_owned();
    }
    if lower.contains("404") || lower.contains("latest.json") || lower.contains("not found") {
        return "No update information was found for the latest release.".to_owned();
    }
    raw.lines()
        .next()
        .map(|l| l.trim().chars().take(160).collect::<String>())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Could not check for updates.".to_owned())
}

fn sanitize_notes(notes: Option<String>) -> Option<String> {
    let trimmed = notes?.trim().to_owned();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(MAX_NOTES_LEN).collect())
}

fn notify_ready(app: &AppHandle, version: &str) {
    let focused = app
        .get_webview_window(windows::MAIN)
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false);
    if focused {
        return;
    }
    if let Err(e) = app
        .notification()
        .builder()
        .title(format!("ArchaDev {version} is ready"))
        .body("Restart to update.")
        .show()
    {
        tracing::warn!(error = %e, "failed to show update ready notification");
    }
}

fn finish_error(app: &AppHandle, state: &UpdaterState, manual: bool, raw_err: &str) {
    tracing::warn!(manual, error = %raw_err, "update check/download failed");
    state.update_and_emit(app, |inner| {
        inner.in_flight = false;
        if inner.state.status == UpdatePhase::Ready {
            return;
        }
        if manual {
            inner.state.status = UpdatePhase::Error;
            inner.state.error = Some(friendly_error(raw_err));
            inner.state.percent = None;
            inner.state.checked_at = Some(now_ms());
        } else {
            inner.state.status = UpdatePhase::Idle;
            inner.state.percent = None;
        }
    });
}

async fn download_with_progress(
    app: &AppHandle,
    state: &UpdaterState,
    update: &Update,
) -> tauri_plugin_updater::Result<Vec<u8>> {
    let app_for_progress = app.clone();
    let state_for_progress = state.clone();
    let received = Arc::new(Mutex::new((0_u64, 0_u8)));
    let received_cb = received.clone();

    update
        .download(
            move |chunk_len, content_len| {
                let mut guard = received_cb.lock().expect("progress lock poisoned");
                guard.0 = guard.0.saturating_add(chunk_len as u64);
                let pct = content_len.map_or(guard.1, |total| {
                    #[allow(clippy::cast_possible_truncation)]
                    guard
                        .0
                        .saturating_mul(100)
                        .checked_div(total)
                        .map_or(0, |p| p.min(100) as u8)
                });
                if pct != guard.1 {
                    guard.1 = pct;
                    drop(guard);
                    state_for_progress.update_and_emit(&app_for_progress, |inner| {
                        if inner.state.status == UpdatePhase::Downloading {
                            inner.state.percent = Some(pct);
                        }
                    });
                }
            },
            || {},
        )
        .await
}

/// Checks GitHub Releases (`latest.json`) and, if a newer version exists, downloads and verifies it.
pub async fn run_check(app: &AppHandle, state: &UpdaterState, manual: bool) -> UpdateStatePayload {
    {
        let mut inner = state.inner.lock().expect("updater state lock poisoned");
        if inner.state.status == UpdatePhase::Disabled
            || inner.state.status == UpdatePhase::Ready
            || inner.in_flight
        {
            return inner.state.clone();
        }
        inner.in_flight = true;
        if manual {
            inner.state.status = UpdatePhase::Checking;
            inner.state.error = None;
            inner.state.percent = None;
        }
    }
    if manual {
        events::emit_update_state(app, &state.snapshot());
    }

    let updater = match app.updater() {
        Ok(u) => u,
        Err(e) => {
            finish_error(app, state, manual, &e.to_string());
            return state.snapshot();
        }
    };

    let maybe_update = match updater.check().await {
        Ok(u) => u,
        Err(e) => {
            finish_error(app, state, manual, &e.to_string());
            return state.snapshot();
        }
    };

    let Some(update) = maybe_update else {
        return state.update_and_emit(app, |inner| {
            inner.in_flight = false;
            inner.state.status = UpdatePhase::UpToDate;
            inner.state.version = None;
            inner.state.notes = None;
            inner.state.percent = None;
            inner.state.error = None;
            inner.state.checked_at = Some(now_ms());
        });
    };

    let next_version = update.version.clone();
    let notes = sanitize_notes(update.body.clone());
    state.update_and_emit(app, |inner| {
        inner.state.status = UpdatePhase::Downloading;
        inner.state.version = Some(next_version.clone());
        inner.state.notes.clone_from(&notes);
        inner.state.percent = Some(0);
        inner.state.error = None;
        inner.state.checked_at = Some(now_ms());
    });

    let bytes = match download_with_progress(app, state, &update).await {
        Ok(b) => b,
        Err(e) => {
            finish_error(app, state, manual, &e.to_string());
            return state.snapshot();
        }
    };

    let should_announce = {
        let mut inner = state.inner.lock().expect("updater state lock poisoned");
        inner.in_flight = false;
        inner.pending = Some(PendingUpdate { update, bytes });
        inner.state.status = UpdatePhase::Ready;
        inner.state.version = Some(next_version.clone());
        inner.state.notes = notes;
        inner.state.percent = Some(100);
        inner.state.error = None;
        inner.state.checked_at = Some(now_ms());
        let first_time = inner.announced_version.as_deref() != Some(next_version.as_str());
        if first_time {
            inner.announced_version = Some(next_version.clone());
        }
        first_time
    };
    let final_state = state.snapshot();
    events::emit_update_state(app, &final_state);
    if should_announce {
        notify_ready(app, &next_version);
    }
    final_state
}

/// Legacy DTO command used by `packages/platform`'s `updater.check()`.
#[tauri::command]
pub async fn check_for_updates(
    app: AppHandle,
    state: State<'_, UpdaterState>,
) -> Result<UpdateStatus, CommandError> {
    let next = run_check(&app, &state, true).await;
    Ok(UpdateStatus {
        current_version: next.current_version,
        available: match next.status {
            UpdatePhase::Downloading | UpdatePhase::Ready => next.version,
            _ => None,
        },
    })
}

/// Returns the current updater state snapshot (used by `Settings -> About` and `UpdateCard`).
#[tauri::command]
#[allow(clippy::unnecessary_wraps)]
pub fn get_update_state(
    state: State<'_, UpdaterState>,
) -> Result<UpdateStatePayload, CommandError> {
    Ok(state.snapshot())
}

/// Triggers a manual update check and returns the resulting state snapshot.
#[tauri::command]
pub async fn check_update_state(
    app: AppHandle,
    state: State<'_, UpdaterState>,
) -> Result<UpdateStatePayload, CommandError> {
    Ok(run_check(&app, &state, true).await)
}

/// Installs the downloaded (already signature-verified) update and restarts the app.
#[tauri::command]
pub fn install_update(
    app: AppHandle,
    state: State<'_, UpdaterState>,
) -> Result<InstallReply, CommandError> {
    let pending = {
        let mut inner = state.inner.lock().expect("updater state lock poisoned");
        if inner.state.status != UpdatePhase::Ready {
            return Ok(InstallReply {
                installed: false,
                blocked: Vec::new(),
            });
        }
        inner.pending.take()
    };

    let Some(pending) = pending else {
        return Ok(InstallReply {
            installed: false,
            blocked: Vec::new(),
        });
    };

    if let Err(e) = pending.update.install(pending.bytes) {
        let msg = e.to_string();
        tracing::error!(error = %msg, "failed to install update");
        state.update_and_emit(&app, |inner| {
            inner.state.status = UpdatePhase::Error;
            inner.state.error = Some(friendly_error(&msg));
            inner.state.percent = None;
            inner.state.checked_at = Some(now_ms());
        });
        return Err(CommandError::new("update_install_failed", msg));
    }

    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_reason_precedence() {
        assert_eq!(
            disabled_reason(true, false, true),
            Some("Updates are off in development builds.")
        );
        assert_eq!(
            disabled_reason(false, true, true),
            Some("Updates are turned off by ARCHA_DISABLE_UPDATES.")
        );
        assert_eq!(
            disabled_reason(false, false, false),
            Some("Updates are not configured in this build (missing signing public key).")
        );
        assert_eq!(disabled_reason(false, false, true), None);
    }

    #[test]
    fn friendly_error_maps_common_failures() {
        assert_eq!(
            friendly_error("error sending request: dns error"),
            "Could not reach GitHub. Check your internet connection."
        );
        assert_eq!(
            friendly_error("HTTP status 429 Too Many Requests"),
            "GitHub is limiting requests right now. Try again in a few minutes."
        );
        assert_eq!(
            friendly_error("HTTP 404 Not Found for latest.json"),
            "No update information was found for the latest release."
        );
        assert_eq!(
            friendly_error("minisign signature verification failed"),
            "Update signature verification failed. The download was discarded."
        );
    }

    #[test]
    fn sanitize_notes_trims_and_caps_length() {
        assert_eq!(sanitize_notes(None), None);
        assert_eq!(sanitize_notes(Some("   \n  ".into())), None);
        let long = "a".repeat(MAX_NOTES_LEN + 50);
        assert_eq!(sanitize_notes(Some(long)).unwrap().len(), MAX_NOTES_LEN);
    }

    #[test]
    fn initial_state_reflects_disabled_reason() {
        let off = UpdaterState::new("2.0.0".into(), Some("off".into()));
        let snap = off.snapshot();
        assert_eq!(snap.status, UpdatePhase::Disabled);
        assert_eq!(snap.reason.as_deref(), Some("off"));

        let on = UpdaterState::new("2.0.0".into(), None);
        let snap = on.snapshot();
        assert_eq!(snap.status, UpdatePhase::Idle);
        assert_eq!(snap.reason, None);
    }
}
