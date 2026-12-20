use archa_core::JobId;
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

// Sent to the UI as the `export:progress` event (apps/desktop/src/events.rs). `job_id` lets the UI show one bar per job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ExportProgress {
    pub job_id: JobId,
    pub phase: ExportPhase,
    pub done: u32,
    pub total: u32,
}

impl ExportProgress {
    #[must_use]
    pub fn new(job_id: &JobId, phase: ExportPhase, done: u32, total: u32) -> Self {
        Self {
            job_id: job_id.clone(),
            phase,
            done,
            total,
        }
    }
}

/// Result of an export that wrote a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ExportOutcome {
    pub path: String,
    #[ts(type = "number")]
    pub bytes: u64,
}
