use archa_core::Id;
use serde::{Deserialize, Serialize};

/// A slide is a top-level frame shown at its own ratio (see docs/knowledge/04-glossary.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Slide {
    pub id: Id,
    pub name: String,
    pub frame_id: Id,
}
