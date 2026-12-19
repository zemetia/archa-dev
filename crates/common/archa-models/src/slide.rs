use archa_core::Id;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A slide is a top-level frame shown at its own ratio (see docs/knowledge/04-glossary.md).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Slide {
    pub id: Id,
    pub name: String,
    pub frame_id: Id,
}
