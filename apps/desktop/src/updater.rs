//! Auto-updater backed by `tauri-plugin-updater` and GitHub Releases (`latest.json`).
//!
//! Mirrors Electron 1.20.0's `apps/desktop/src/main/updater.ts` and `update-gate.ts`:
//! - Background check starts after [`FIRST_CHECK_DELAY`] (30s) and repeats every [`CHECK_INTERVAL`] (4h).
//! - Background failures are logged quietly; only manual checks surface an `error` state in the UI.
//! - Manual check while a background check is in flight transitions state to `checking`.
//! - Downloaded installers are signature-verified by `tauri-plugin-updater` (minisign) using
//!   `plugins.updater.pubkey` in `tauri.conf.json`. When no public key is configured (or in dev builds
//!   or when `ARCHA_DISABLE_UPDATES=1`), updates stay `disabled`.
//! - `install_update` probes every open window before restarting; unsaved documents, active agents,
//!   or unresponsive windows block the restart unless `force: true` is passed.

use std::collections::HashMap;
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use archa_api::dto::UpdateStatus;
use serde::{Deserialize, Serialize};
use tauri::{App, AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::commands::CommandError;
use crate::{events, windows};

/// Delay before the first background update check after launch.
pub const FIRST_CHECK_DELAY: Duration = Duration::from_secs(30);
/// Interval between subsequent background update checks.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(4 * 60 * 60);
/// Timeout per open window when probing for unsaved documents / active agents.
pub const PROBE_TIMEOUT: Duration = Duration::from_millis(1500);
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

/// Per-window blocker report matching `windowBlockersSchema` in `packages/legacy/protocol/src/update.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowBlockers {
    pub window: String,
    pub unsaved: Vec<String>,
    pub running: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unresponsive: Option<bool>,
}

/// Answer from a single window to an `update:probe` event.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct WindowBlockersReply {
    pub unsaved: Vec<String>,
    pub running: u32,
}

/// Reply shape matching Electron's `InstallReply`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct InstallReply {
    pub installed: bool,
    pub blocked: Vec<WindowBlockers>,
}

/// Outcome of requesting to begin a check on the state machine.
#[derive(Clone, Debug, PartialEq, Eq)]
enum BeginCheckOutcome {
    /// Caller should execute the network check (and emit `state` if `manual`).
    Start,
    /// A check is already in flight; caller must NOT start a second one, but should return/emit `state`.
    AlreadyInFlight { emit: bool },
    /// Updates are disabled or already ready to install.
    Ignored,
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
    probe_seq: u64,
    pending_probes: HashMap<u64, (String, SyncSender<WindowBlockersReply>)>,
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
                probe_seq: 0,
                pending_probes: HashMap::new(),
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

    fn begin_check(&self, manual: bool) -> (BeginCheckOutcome, UpdateStatePayload) {
        let mut inner = self.inner.lock().expect("updater state lock poisoned");
        if inner.state.status == UpdatePhase::Disabled || inner.state.status == UpdatePhase::Ready {
            return (BeginCheckOutcome::Ignored, inner.state.clone());
        }
        if inner.in_flight {
            let emit = if manual && inner.state.status != UpdatePhase::Downloading {
                inner.state.status = UpdatePhase::Checking;
                inner.state.error = None;
                inner.state.percent = None;
                true
            } else {
                false
            };
            return (
                BeginCheckOutcome::AlreadyInFlight { emit },
                inner.state.clone(),
            );
        }
        inner.in_flight = true;
        if manual {
            inner.state.status = UpdatePhase::Checking;
            inner.state.error = None;
            inner.state.percent = None;
        }
        (BeginCheckOutcome::Start, inner.state.clone())
    }

    fn mark_up_to_date(&self, checked_at: u64) -> UpdateStatePayload {
        let mut inner = self.inner.lock().expect("updater state lock poisoned");
        inner.in_flight = false;
        inner.state.status = UpdatePhase::UpToDate;
        inner.state.version = None;
        inner.state.notes = None;
        inner.state.percent = None;
        inner.state.error = None;
        inner.state.checked_at = Some(checked_at);
        inner.state.clone()
    }

    fn mark_downloading(
        &self,
        version: String,
        notes: Option<String>,
        checked_at: u64,
    ) -> UpdateStatePayload {
        let mut inner = self.inner.lock().expect("updater state lock poisoned");
        inner.state.status = UpdatePhase::Downloading;
        inner.state.version = Some(version);
        inner.state.notes = notes;
        inner.state.percent = Some(0);
        inner.state.error = None;
        inner.state.checked_at = Some(checked_at);
        inner.state.clone()
    }

    fn mark_progress(&self, percent: u8) -> Option<UpdateStatePayload> {
        let mut inner = self.inner.lock().expect("updater state lock poisoned");
        if inner.state.status != UpdatePhase::Downloading {
            return None;
        }
        inner.state.percent = Some(percent);
        Some(inner.state.clone())
    }

    fn mark_ready_state(
        &self,
        version: String,
        notes: Option<String>,
        checked_at: u64,
        pending: Option<PendingUpdate>,
    ) -> (UpdateStatePayload, bool) {
        let mut inner = self.inner.lock().expect("updater state lock poisoned");
        inner.in_flight = false;
        if let Some(p) = pending {
            inner.pending = Some(p);
        }
        inner.state.status = UpdatePhase::Ready;
        inner.state.version = Some(version.clone());
        inner.state.notes = notes;
        inner.state.percent = Some(100);
        inner.state.error = None;
        inner.state.checked_at = Some(checked_at);
        let first_time = inner.announced_version.as_deref() != Some(version.as_str());
        if first_time {
            inner.announced_version = Some(version);
        }
        (inner.state.clone(), first_time)
    }

    fn mark_error(&self, manual: bool, raw_err: &str, checked_at: u64) -> UpdateStatePayload {
        let mut inner = self.inner.lock().expect("updater state lock poisoned");
        inner.in_flight = false;
        if inner.state.status == UpdatePhase::Ready {
            return inner.state.clone();
        }
        if manual {
            inner.state.status = UpdatePhase::Error;
            inner.state.error = Some(friendly_error(raw_err));
            inner.state.percent = None;
            inner.state.checked_at = Some(checked_at);
        } else {
            inner.state.status = UpdatePhase::Idle;
            inner.state.percent = None;
        }
        inner.state.clone()
    }

    fn register_probe(&self, target_label: String) -> (u64, mpsc::Receiver<WindowBlockersReply>) {
        let (tx, rx) = mpsc::sync_channel(1);
        let mut inner = self.inner.lock().expect("updater state lock poisoned");
        inner.probe_seq += 1;
        let id = inner.probe_seq;
        inner.pending_probes.insert(id, (target_label, tx));
        (id, rx)
    }

    fn remove_probe(&self, id: u64) {
        let mut inner = self.inner.lock().expect("updater state lock poisoned");
        inner.pending_probes.remove(&id);
    }

    /// Resolves a pending probe only if `caller_label` matches the window label the probe was
    /// issued for; replies from other windows are ignored without consuming the probe.
    fn resolve_probe(&self, id: u64, caller_label: &str, reply: WindowBlockersReply) -> bool {
        let tx = {
            let mut inner = self.inner.lock().expect("updater state lock poisoned");
            match inner.pending_probes.get(&id) {
                Some((expected_label, _)) if expected_label == caller_label => {
                    inner.pending_probes.remove(&id).map(|(_, tx)| tx)
                }
                _ => None,
            }
        };
        if let Some(tx) = tx {
            let _ = tx.try_send(reply);
            return true;
        }
        false
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Pure helper mirroring Electron's `probeWindows`: merges per-window replies, marks timed-out
/// windows as `unresponsive: true` (fail-closed), and numbers duplicate window titles.
fn collect_blockers(results: Vec<(String, Option<WindowBlockersReply>)>) -> Vec<WindowBlockers> {
    let mut totals: HashMap<String, usize> = HashMap::new();
    for (title, _) in &results {
        *totals.entry(title.clone()).or_insert(0) += 1;
    }
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut blocked = Vec::new();
    for (title, reply) in results {
        let n = seen.entry(title.clone()).or_insert(0);
        *n += 1;
        let display = if totals.get(&title).copied().unwrap_or(0) > 1 {
            format!("{title} ({n})")
        } else {
            title
        };
        match reply {
            None => blocked.push(WindowBlockers {
                window: display,
                unsaved: Vec::new(),
                running: 0,
                unresponsive: Some(true),
            }),
            Some(r) if !r.unsaved.is_empty() || r.running > 0 => blocked.push(WindowBlockers {
                window: display,
                unsaved: r.unsaved,
                running: r.running,
                unresponsive: None,
            }),
            Some(_) => {}
        }
    }
    blocked
}

/// Evaluates whether an install attempt may proceed given readiness, `force`, and probed blockers.
fn evaluate_install_gate(
    status: UpdatePhase,
    force: bool,
    blocked: Vec<WindowBlockers>,
) -> Option<InstallReply> {
    if status != UpdatePhase::Ready {
        return Some(InstallReply {
            installed: false,
            blocked: Vec::new(),
        });
    }
    if !force && !blocked.is_empty() {
        return Some(InstallReply {
            installed: false,
            blocked,
        });
    }
    None
}

async fn probe_all_windows(app: &AppHandle, state: &UpdaterState) -> Vec<WindowBlockers> {
    let windows: Vec<_> = app.webview_windows().into_values().collect();
    if windows.is_empty() {
        return Vec::new();
    }

    let mut handles = Vec::with_capacity(windows.len());
    for win in windows {
        let title = win.title().unwrap_or_else(|_| win.label().to_owned());
        let (id, rx) = state.register_probe(win.label().to_owned());
        if let Err(e) = win.emit(events::UPDATE_PROBE, id) {
            tracing::warn!(error = %e, window = %title, "failed to emit update probe");
            state.remove_probe(id);
            handles.push((title, None));
            continue;
        }
        let state_for_wait = state.clone();
        let waiter = tauri::async_runtime::spawn_blocking(move || {
            let reply = rx.recv_timeout(PROBE_TIMEOUT).ok();
            state_for_wait.remove_probe(id);
            reply
        });
        handles.push((title, Some(waiter)));
    }

    let mut results = Vec::with_capacity(handles.len());
    for (title, waiter) in handles {
        let reply = match waiter {
            None => None,
            Some(h) => h.await.ok().flatten(),
        };
        results.push((title, reply));
    }
    collect_blockers(results)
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

fn emit_error(app: &AppHandle, state: &UpdaterState, manual: bool, raw_err: &str) {
    tracing::warn!(manual, error = %raw_err, "update check/download failed");
    let snap = state.mark_error(manual, raw_err, now_ms());
    events::emit_update_state(app, &snap);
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
                    if let Some(snap) = state_for_progress.mark_progress(pct) {
                        events::emit_update_state(&app_for_progress, &snap);
                    }
                }
            },
            || {},
        )
        .await
}

/// Checks GitHub Releases (`latest.json`) and, if a newer version exists, downloads and verifies it.
pub async fn run_check(app: &AppHandle, state: &UpdaterState, manual: bool) -> UpdateStatePayload {
    let (outcome, snap) = state.begin_check(manual);
    match outcome {
        BeginCheckOutcome::Ignored => return snap,
        BeginCheckOutcome::AlreadyInFlight { emit } => {
            if emit {
                events::emit_update_state(app, &snap);
            }
            return snap;
        }
        BeginCheckOutcome::Start => {
            if manual {
                events::emit_update_state(app, &snap);
            }
        }
    }

    let updater = match app.updater() {
        Ok(u) => u,
        Err(e) => {
            emit_error(app, state, manual, &e.to_string());
            return state.snapshot();
        }
    };

    let maybe_update = match updater.check().await {
        Ok(u) => u,
        Err(e) => {
            emit_error(app, state, manual, &e.to_string());
            return state.snapshot();
        }
    };

    let Some(update) = maybe_update else {
        let up_to_date = state.mark_up_to_date(now_ms());
        events::emit_update_state(app, &up_to_date);
        return up_to_date;
    };

    let next_version = update.version.clone();
    let notes = sanitize_notes(update.body.clone());
    let dl_state = state.mark_downloading(next_version.clone(), notes.clone(), now_ms());
    events::emit_update_state(app, &dl_state);

    let bytes = match download_with_progress(app, state, &update).await {
        Ok(b) => b,
        Err(e) => {
            emit_error(app, state, manual, &e.to_string());
            return state.snapshot();
        }
    };

    let (final_state, should_announce) = state.mark_ready_state(
        next_version.clone(),
        notes,
        now_ms(),
        Some(PendingUpdate { update, bytes }),
    );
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

/// Receives a window's answer to an `update:probe` event.
///
/// Only accepts replies whose calling `webview` label matches the window the probe targeted,
/// preventing another window from spoofing or racing a clean reply over an unsaved window.
#[tauri::command]
pub fn reply_update_probe(
    webview: tauri::WebviewWindow,
    state: State<'_, UpdaterState>,
    id: u64,
    unsaved: Vec<String>,
    running: u32,
) {
    let accepted = state.resolve_probe(
        id,
        webview.label(),
        WindowBlockersReply { unsaved, running },
    );
    if !accepted {
        tracing::debug!(
            probe_id = id,
            caller = %webview.label(),
            "ignored update probe reply for another or expired window"
        );
    }
}

/// Installs the downloaded (already signature-verified) update and restarts the app.
///
/// Unless `force` is `true`, probes every open window first and refuses to restart if any window
/// reports unsaved documents, active agent runs, or fails to respond within [`PROBE_TIMEOUT`].
#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    state: State<'_, UpdaterState>,
    force: Option<bool>,
) -> Result<InstallReply, CommandError> {
    let status = state.snapshot().status;
    if let Some(early) = evaluate_install_gate(status, force.unwrap_or(false), Vec::new()) {
        return Ok(early);
    }

    let forced = force.unwrap_or(false);
    if !forced {
        let blocked = probe_all_windows(&app, &state).await;
        if let Some(early) = evaluate_install_gate(status, false, blocked) {
            return Ok(early);
        }
    }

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
        let snap = state.mark_error(true, &msg, now_ms());
        events::emit_update_state(&app, &snap);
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
        assert_eq!(
            friendly_error("invalid signature on connection stream"),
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

    #[test]
    fn manual_check_during_background_check_returns_checking() {
        let state = UpdaterState::new("2.0.0".into(), None);
        let (bg_outcome, bg_snap) = state.begin_check(false);
        assert_eq!(bg_outcome, BeginCheckOutcome::Start);
        assert_eq!(bg_snap.status, UpdatePhase::Idle);

        let (manual_outcome, manual_snap) = state.begin_check(true);
        assert_eq!(
            manual_outcome,
            BeginCheckOutcome::AlreadyInFlight { emit: true }
        );
        assert_eq!(manual_snap.status, UpdatePhase::Checking);
    }

    #[test]
    fn state_machine_full_update_lifecycle() {
        let state = UpdaterState::new("2.0.0".into(), None);
        assert_eq!(state.begin_check(true).0, BeginCheckOutcome::Start);

        let dl = state.mark_downloading("2.1.0".into(), Some("Fixes".into()), 100);
        assert_eq!(dl.status, UpdatePhase::Downloading);
        assert_eq!(dl.percent, Some(0));

        // Manual check while downloading must preserve Downloading state.
        let (during_dl, snap_dl) = state.begin_check(true);
        assert_eq!(
            during_dl,
            BeginCheckOutcome::AlreadyInFlight { emit: false }
        );
        assert_eq!(snap_dl.status, UpdatePhase::Downloading);

        let prog = state.mark_progress(55).unwrap();
        assert_eq!(prog.percent, Some(55));

        let (ready, announce_first) =
            state.mark_ready_state("2.1.0".into(), Some("Fixes".into()), 200, None);
        assert_eq!(ready.status, UpdatePhase::Ready);
        assert_eq!(ready.percent, Some(100));
        assert!(announce_first);

        // Background failure after Ready must not clobber Ready.
        let after_err = state.mark_error(false, "dns error", 300);
        assert_eq!(after_err.status, UpdatePhase::Ready);

        // Re-marking same version does not re-announce.
        let (_, announce_second) =
            state.mark_ready_state("2.1.0".into(), Some("Fixes".into()), 400, None);
        assert!(!announce_second);

        // Ignored once Ready.
        assert_eq!(state.begin_check(true).0, BeginCheckOutcome::Ignored);
    }

    #[test]
    fn background_vs_manual_error_and_up_to_date() {
        let state = UpdaterState::new("2.0.0".into(), None);
        let _ = state.begin_check(false);
        let bg_err = state.mark_error(false, "offline", 10);
        assert_eq!(bg_err.status, UpdatePhase::Idle);
        assert_eq!(bg_err.error, None);

        let _ = state.begin_check(true);
        let manual_err = state.mark_error(true, "offline", 20);
        assert_eq!(manual_err.status, UpdatePhase::Error);
        assert_eq!(
            manual_err.error.as_deref(),
            Some("Could not reach GitHub. Check your internet connection.")
        );

        let _ = state.begin_check(true);
        let up = state.mark_up_to_date(30);
        assert_eq!(up.status, UpdatePhase::UpToDate);
        assert_eq!(up.error, None);
        assert_eq!(up.checked_at, Some(30));
    }

    #[test]
    fn install_gate_blocks_unsaved_or_running_unless_forced() {
        let blocker = WindowBlockers {
            window: "ArchaDev".into(),
            unsaved: vec!["Hero".into()],
            running: 1,
            unresponsive: None,
        };

        assert_eq!(
            evaluate_install_gate(UpdatePhase::Idle, false, vec![blocker.clone()]),
            Some(InstallReply {
                installed: false,
                blocked: Vec::new(),
            })
        );
        assert_eq!(
            evaluate_install_gate(UpdatePhase::Ready, false, vec![blocker.clone()]),
            Some(InstallReply {
                installed: false,
                blocked: vec![blocker.clone()],
            })
        );
        assert_eq!(
            evaluate_install_gate(UpdatePhase::Ready, false, Vec::new()),
            None
        );
        assert_eq!(
            evaluate_install_gate(UpdatePhase::Ready, true, vec![blocker]),
            None
        );
    }

    #[test]
    fn collect_blockers_marks_unresponsive_and_numbers_duplicates() {
        let blocked = collect_blockers(vec![
            (
                "ArchaDev".into(),
                Some(WindowBlockersReply {
                    unsaved: Vec::new(),
                    running: 0,
                }),
            ),
            (
                "ArchaDev".into(),
                Some(WindowBlockersReply {
                    unsaved: vec!["Deck".into()],
                    running: 0,
                }),
            ),
            ("ArchaDev".into(), None),
        ]);
        assert_eq!(blocked.len(), 2);
        assert_eq!(blocked[0].window, "ArchaDev (2)");
        assert_eq!(blocked[0].unsaved, vec!["Deck"]);
        assert_eq!(blocked[0].unresponsive, None);
        assert_eq!(blocked[1].window, "ArchaDev (3)");
        assert_eq!(blocked[1].unresponsive, Some(true));
    }

    #[test]
    fn resolve_probe_delivers_reply_once() {
        let state = UpdaterState::new("2.0.0".into(), None);
        let (id, rx) = state.register_probe("main".into());
        assert!(state.resolve_probe(
            id,
            "main",
            WindowBlockersReply {
                unsaved: vec!["Landing".into()],
                running: 2,
            },
        ));
        let got = rx.recv_timeout(Duration::from_millis(200)).unwrap();
        assert_eq!(got.unsaved, vec!["Landing"]);
        assert_eq!(got.running, 2);
        assert!(!state.resolve_probe(
            id,
            "main",
            WindowBlockersReply {
                unsaved: Vec::new(),
                running: 0,
            },
        ));
    }

    #[test]
    fn resolve_probe_ignores_wrong_window_label() {
        let state = UpdaterState::new("2.0.0".into(), None);
        let (id_a, rx_a) = state.register_probe("window-a".into());
        // Window B tries to answer window A's probe with a "clean" reply: must be ignored.
        assert!(!state.resolve_probe(
            id_a,
            "window-b",
            WindowBlockersReply {
                unsaved: Vec::new(),
                running: 0,
            },
        ));
        assert!(rx_a.try_recv().is_err());

        // Window A's real reply still resolves the probe intact.
        assert!(state.resolve_probe(
            id_a,
            "window-a",
            WindowBlockersReply {
                unsaved: vec!["Unsaved Doc".into()],
                running: 1,
            },
        ));
        let got = rx_a.recv_timeout(Duration::from_millis(200)).unwrap();
        assert_eq!(got.unsaved, vec!["Unsaved Doc"]);
        assert_eq!(got.running, 1);
    }
}
