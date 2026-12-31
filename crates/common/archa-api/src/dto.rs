//! Small request/response types the UI needs that are not part of the document model.

use archa_core::JobId;
use archa_export::{ExportFormat, ExportQuality, QualityPreset};
use archa_models::{DocumentSummary, ImportReport, Op};
use serde::{Deserialize, Serialize};

use crate::Id;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct DocumentInspection {
    pub id: Id,
    pub name: String,
    pub pages: u32,
    pub frames: u32,
    pub nodes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct UpdateStatus {
    pub current_version: String,
    /// Version offered by the update server, if newer.
    pub available: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct BrowserStatus {
    pub available: bool,
    /// Name of the persistent web profile the in-app browser uses.
    pub profile: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct AgentRunRequest {
    pub prompt: String,
    pub model: Option<String>,
    pub document: Option<Id>,
}

/// What the UI decides about an export: the file path and the job id; Rust writes the file.
/// Where the renderer laid a node out (text sizes need the font metrics only the renderer has).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct NodeGeometry {
    pub id: Id,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ExportDocumentRequest {
    pub id: Id,
    pub format: ExportFormat,
    pub quality: QualityPreset,
    pub path: String,
    pub job_id: JobId,
    /// Optional subset of node IDs to export in order (Selection / Range). `None` exports all visible frames.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub node_ids: Option<Vec<Id>>,
    /// Optional Advanced quality override. When set, takes precedence over `quality`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub quality_override: Option<ExportQuality>,
    /// The laid-out boxes the person sees (auto-layout positions, measured text). Rust's own layout has no
    /// font metrics, so a document straight from disk would otherwise export with stale sizes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub geometry: Option<Vec<NodeGeometry>>,
}

/// Request to export one or more frames as a static responsive website directory (and optional `.zip`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ExportWebsiteRequest {
    pub id: Id,
    pub dir: String,
    pub job_id: JobId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub site_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub node_ids: Option<Vec<Id>>,
    #[serde(default)]
    pub optimize_images: bool,
    #[serde(default)]
    pub zip: bool,
}

/// Request to capture a live `http(s)` web page from the in-app browser and import it as canvas layers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ImportCaptureRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub doc_id: Option<Id>,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub section: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub viewport: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub y: Option<f64>,
}

/// Result of importing a captured web page onto the canvas.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ImportCaptureOutcome {
    pub doc_id: Id,
    pub root_id: Id,
    pub url: String,
    pub frames: u32,
    pub texts: u32,
    pub images: u32,
    pub vectors: u32,
    pub dropped: u32,
}

/// One top-level frame of a page: what an overview needs, no children.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct FrameInfo {
    pub id: Id,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Nodes inside it (the frame itself not counted).
    pub nodes: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PageState {
    pub id: Id,
    pub name: String,
    pub root_id: Id,
    pub frames: Vec<FrameInfo>,
}

/// Overview of an open document (the `get_state` tool and the UI's first call after opening one).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DocumentState {
    pub document: DocumentSummary,
    pub active: bool,
    pub pages: Vec<PageState>,
    pub nodes: u32,
    pub variables: u32,
    pub comments: u32,
    /// What the import found: dropped (unknown) fields and warnings. Only for documents read from a `.archa` file.
    pub report: Option<ImportReport>,
    /// The other documents open right now.
    pub others: Vec<DocumentSummary>,
}

/// Result of opening a document: its list row, plus the import report for `.archa` files.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct OpenedDocument {
    pub summary: DocumentSummary,
    pub report: Option<ImportReport>,
}

/// Result of applying a mutation batch (or undo/redo) to a live document session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedOps {
    pub doc_id: Id,
    pub revision: u64,
    pub ops: Vec<Op>,
    pub touched: Vec<String>,
    pub dirty: bool,
}
