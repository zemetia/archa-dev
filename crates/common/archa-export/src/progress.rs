use archa_core::JobId;
use serde::{Deserialize, Serialize};

/// Stage of an export job; the same stages as the Electron PDF job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", ts(export))]
pub enum ExportPhase {
    Load,
    Images,
    Page,
    Finish,
    /// Video export: one frame rendered and handed to the encoder.
    Frames,
    /// Video export: the encoder is finishing the file.
    Encode,
}

// Sent to the UI as the `export:progress` event (apps/desktop/src/events.rs). `job_id` lets the UI show one bar per job.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ExportOutcome {
    pub path: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub bytes: u64,
    /// Non-fatal warnings emitted during export (for example font fallbacks, unrenderable glyphs, or skipped corrupt images).
    #[serde(default)]
    pub warnings: Vec<String>,
}
