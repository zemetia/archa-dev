use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Stage of an export job; the same stages as the Electron PDF job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ExportPhase {
    Load,
    Images,
    Page,
    Finish,
}

// Sent to the UI as the `export:progress` event (apps/desktop/src/events.rs).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ExportProgress {
    pub phase: ExportPhase,
    pub done: u32,
    pub total: u32,
}

impl ExportProgress {
    #[must_use]
    pub fn new(phase: ExportPhase, done: u32, total: u32) -> Self {
        Self { phase, done, total }
    }
}
