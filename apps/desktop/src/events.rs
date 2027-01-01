use archa_api::dto::AppliedOps;
use archa_api::{AgentEvent, ExportProgress, Op, PluginDownloadProgress};
use tauri::{AppHandle, Emitter};

/// Event names are the contract with `packages/platform/src/tauri.ts`. Keep in sync.
pub const DOCUMENT_CHANGED: &str = "document:changed";
/// Payload: number of connected local IPC clients (MCP proxies).
pub const AGENTS_CHANGED: &str = "agents:changed";
/// Payload: `{ id }` of a video project an agent tool changed or asked to export.
pub const VIDEO_CHANGED: &str = "video:changed";
/// Payload: `AgentEvent` streamed live from CLI runs (`claude`, `agy`, `codex`).
pub const AGENT_EVENT: &str = "agent:event";
/// Payload: `ExportProgress` (carries `job_id`, so the UI can show one bar per running export).
pub const EXPORT_PROGRESS: &str = "export:progress";
/// Payload: `PluginDownloadProgress`.
pub const PLUGIN_PROGRESS: &str = "plugin:progress";
/// Payload: `BrowserPanelState` matching Electron's `browser:state`.
pub const BROWSER_STATE: &str = "browser:state";
/// Payload: `UpdateStatePayload` matching Electron's `update:state`.
pub const UPDATE_STATE: &str = "update:state";
/// Payload: probe request id (`u64`) asking each window for unsaved docs / running agents.
pub const UPDATE_PROBE: &str = "update:probe";
/// Payload: `OpenIntent` forwarded from a second app instance.
pub const OPEN_INTENT: &str = "open-intent";

pub fn emit_open_intent<R: tauri::Runtime, T: serde::Serialize>(app: &AppHandle<R>, intent: &T) {
    if let Err(e) = app.emit(OPEN_INTENT, intent) {
        tracing::warn!(error = %e, "failed to emit {OPEN_INTENT}");
    }
}

pub fn emit_update_state<R: tauri::Runtime, T: serde::Serialize>(app: &AppHandle<R>, state: &T) {
    if let Err(e) = app.emit(UPDATE_STATE, state) {
        tracing::warn!(error = %e, "failed to emit {UPDATE_STATE}");
    }
}

pub fn emit_browser_state<T: serde::Serialize>(app: &AppHandle, state: &T) {
    if let Err(e) = app.emit(BROWSER_STATE, state) {
        tracing::warn!(error = %e, "failed to emit {BROWSER_STATE}");
    }
}

/// Payload for `document:changed`. Mutations with `AppliedOps` include `revision` + `ops` so the
/// UI can apply a delta instead of refetching the full document; other emitters send `id` only.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentChangedEvent {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ops: Option<Vec<Op>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub touched: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dirty: Option<bool>,
    /// Id of the agent run that caused the change, when known (lets the UI pick the right cursor).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
}

pub fn emit_document_changed(app: &AppHandle, id: &str) {
    emit_document_changed_by(app, id, None);
}

/// Like [`emit_document_changed`], naming the agent run behind the change.
pub fn emit_document_changed_by(app: &AppHandle, id: &str, origin: Option<&str>) {
    let payload = DocumentChangedEvent {
        id: id.to_owned(),
        revision: None,
        ops: None,
        touched: None,
        dirty: None,
        origin: origin.map(str::to_owned),
    };
    if let Err(e) = app.emit(DOCUMENT_CHANGED, &payload) {
        tracing::warn!(error = %e, "failed to emit {DOCUMENT_CHANGED}");
    }
}

pub fn emit_document_changed_delta(app: &AppHandle, applied: &AppliedOps) {
    let payload = DocumentChangedEvent {
        id: applied.doc_id.as_str().to_owned(),
        revision: Some(applied.revision),
        ops: Some(applied.ops.clone()),
        touched: Some(
            applied
                .touched
                .iter()
                .map(|id| id.as_str().to_owned())
                .collect(),
        ),
        dirty: Some(applied.dirty),
        origin: None,
    };
    if let Err(e) = app.emit(DOCUMENT_CHANGED, &payload) {
        tracing::warn!(error = %e, "failed to emit {DOCUMENT_CHANGED}");
    }
}

pub fn emit_video_changed(app: &AppHandle, id: &str) {
    if let Err(e) = app.emit(VIDEO_CHANGED, serde_json::json!({ "id": id })) {
        tracing::warn!(error = %e, "failed to emit {VIDEO_CHANGED}");
    }
}

/// `video:changed` for the open project when a relink rewrote it. Only that one: the studio opens any other project
/// that announces a change (it follows the agent), and the others are read fresh from disk when opened.
pub fn emit_relinked(app: &AppHandle, ids: &[String], open: Option<&str>) {
    if let Some(id) = open.filter(|open| ids.iter().any(|id| id == open)) {
        emit_video_changed(app, id);
    }
}

pub fn emit_agents_changed(app: &AppHandle, count: usize) {
    if let Err(e) = app.emit(AGENTS_CHANGED, count) {
        tracing::warn!(error = %e, "failed to emit {AGENTS_CHANGED}");
    }
}

/// The `agent:event` payload: the event plus the id of the run that produced it, so the UI can
/// route it to the right conversation (never "whichever chat is on screen").
pub fn agent_event_payload(
    event: &AgentEvent,
    run_id: Option<&str>,
) -> Result<serde_json::Value, serde_json::Error> {
    let mut val = serde_json::to_value(event)?;
    if let (Some(rid), Some(obj)) = (run_id, val.as_object_mut()) {
        obj.insert(
            "runId".to_owned(),
            serde_json::Value::String(rid.to_owned()),
        );
    }
    Ok(val)
}

pub fn emit_agent_event(app: &AppHandle, run_id: Option<&str>, event: &AgentEvent) {
    let payload = match agent_event_payload(event, run_id) {
        Ok(val) => val,
        Err(e) => {
            tracing::warn!(error = %e, "failed to serialize {AGENT_EVENT}");
            return;
        }
    };
    if let Err(e) = app.emit(AGENT_EVENT, payload) {
        tracing::warn!(error = %e, "failed to emit {AGENT_EVENT}");
    }
}

/// A progress callback for `archa-api` that forwards every report to the UI.
pub fn export_progress_sink(app: AppHandle) -> impl FnMut(ExportProgress) {
    move |progress| {
        if let Err(e) = app.emit(EXPORT_PROGRESS, &progress) {
            tracing::warn!(error = %e, "failed to emit {EXPORT_PROGRESS}");
        }
    }
}

pub fn plugin_progress_sink(app: AppHandle) -> impl FnMut(PluginDownloadProgress) {
    move |progress| {
        if let Err(e) = app.emit(PLUGIN_PROGRESS, &progress) {
            tracing::warn!(error = %e, "failed to emit {PLUGIN_PROGRESS}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::agent_event_payload;
    use archa_api::AgentEvent;

    #[test]
    fn agent_events_carry_the_run_id_of_their_run() {
        let ev = AgentEvent::Text {
            text: "hello".to_owned(),
        };
        let a = agent_event_payload(&ev, Some("run-a")).unwrap();
        let b = agent_event_payload(&ev, Some("run-b")).unwrap();
        assert_eq!(a["runId"], "run-a");
        assert_eq!(b["runId"], "run-b");
        assert_eq!(a["text"], "hello");
        assert!(
            agent_event_payload(&ev, None)
                .unwrap()
                .get("runId")
                .is_none()
        );
    }

    use super::DocumentChangedEvent;

    #[test]
    fn document_changed_names_the_run_that_caused_it() {
        let ev = DocumentChangedEvent {
            id: "doc-1".to_owned(),
            revision: None,
            ops: None,
            touched: None,
            dirty: None,
            origin: Some("run-7".to_owned()),
        };
        let json = serde_json::to_value(&ev).expect("serialize event");
        assert_eq!(
            json,
            serde_json::json!({ "id": "doc-1", "origin": "run-7" })
        );
    }

    #[test]
    fn document_changed_id_only_omits_delta_fields() {
        let ev = DocumentChangedEvent {
            id: "doc-1".to_owned(),
            revision: None,
            ops: None,
            touched: None,
            dirty: None,
            origin: None,
        };
        let json = serde_json::to_value(&ev).expect("serialize id-only event");
        assert_eq!(json, serde_json::json!({ "id": "doc-1" }));
    }

    #[test]
    fn document_changed_delta_serializes_revision_ops_touched_dirty() {
        let ev = DocumentChangedEvent {
            id: "doc-1".to_owned(),
            revision: Some(4),
            ops: Some(vec![]),
            touched: Some(vec!["node-a".to_owned()]),
            dirty: Some(true),
            origin: None,
        };
        let json = serde_json::to_value(&ev).expect("serialize delta event");
        assert_eq!(
            json,
            serde_json::json!({
                "id": "doc-1",
                "revision": 4,
                "ops": [],
                "touched": ["node-a"],
                "dirty": true,
            })
        );
    }
}
