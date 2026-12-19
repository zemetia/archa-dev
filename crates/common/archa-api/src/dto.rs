//! Small request/response types the UI needs that are not part of the document model.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::Id;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DocumentInspection {
    pub id: Id,
    pub title: String,
    pub frames: u32,
    pub slides: u32,
    pub nodes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UpdateStatus {
    pub current_version: String,
    /// Version offered by the update server, if newer.
    pub available: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BrowserStatus {
    pub available: bool,
    /// Name of the persistent web profile the in-app browser uses.
    pub profile: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AgentRunRequest {
    pub prompt: String,
    pub model: Option<String>,
    pub document: Option<Id>,
}
