use serde::{Deserialize, Serialize};

/// What happened while reading, so nothing is lost silently.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    /// `formatVersion` written in the file's manifest.
    pub file_version: u32,
    /// True when the file is older than [`crate::FORMAT_VERSION`] and was migrated in memory (the file is never touched).
    pub migrated: bool,
    /// Keys present in the file that the model has no field for (the old app drops them too), like
    /// `nodes.abc123.futureProp`. Reported, not kept.
    pub unknown_fields: Vec<String>,
    /// Problems that did not stop the import (dangling children, ...).
    pub warnings: Vec<String>,
}
