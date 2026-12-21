use std::collections::HashSet;

use archa_core::Id;
use serde::{Deserialize, Serialize};

use crate::{ModelError, Node, Slide};

/// Bump together with a migration in `archa-storage` and a fixture in its `tests/fixtures/`.
pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Document {
    pub id: Id,
    pub title: String,
    pub format_version: u32,
    /// Top-level frames (pages / artboards).
    pub frames: Vec<Node>,
    pub slides: Vec<Slide>,
}

/// Row shown in document lists: no body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct DocumentSummary {
    pub id: Id,
    pub title: String,
    /// Unix seconds.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub updated_at: i64,
}

impl Document {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            id: Id::new(),
            title: title.into(),
            format_version: FORMAT_VERSION,
            frames: Vec::new(),
            slides: Vec::new(),
        }
    }

    /// Structural checks: title, version, unique node ids, slides point at real frames.
    pub fn validate(&self) -> Result<(), ModelError> {
        if self.title.trim().is_empty() {
            return Err(ModelError::EmptyTitle);
        }
        if self.format_version == 0 || self.format_version > FORMAT_VERSION {
            return Err(ModelError::UnsupportedVersion(self.format_version));
        }
        let mut all = Vec::new();
        for frame in &self.frames {
            frame.walk(&mut all);
        }
        let mut seen = HashSet::new();
        for node in &all {
            if !seen.insert(node.id.as_str()) {
                return Err(ModelError::DuplicateId(node.id.to_string()));
            }
        }
        for slide in &self.slides {
            if !self.frames.iter().any(|f| f.id == slide.frame_id) {
                return Err(ModelError::DanglingSlide {
                    slide: slide.id.to_string(),
                    frame: slide.frame_id.to_string(),
                });
            }
        }
        Ok(())
    }
}
