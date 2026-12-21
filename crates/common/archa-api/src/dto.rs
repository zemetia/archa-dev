//! Small request/response types the UI needs that are not part of the document model.

use archa_core::JobId;
use archa_export::{ExportFormat, QualityPreset};
use serde::{Deserialize, Serialize};

use crate::Id;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct DocumentInspection {
    pub id: Id,
    pub title: String,
    pub frames: u32,
    pub slides: u32,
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ExportDocumentRequest {
    pub id: Id,
    pub format: ExportFormat,
    pub quality: QualityPreset,
    pub path: String,
    pub job_id: JobId,
}
