use std::collections::BTreeMap;

use archa_core::Id;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::style::{Effect, Paint, Sizing, Stroke, one, yes};

const fn hundred() -> f64 {
    100.0
}

/// Fields every node carries (the old `base` of the zod schema). Flattened into each node struct.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct NodeBase {
    pub id: Id,
    /// Human-readable layer name.
    pub name: String,
    #[serde(default)]
    pub parent_id: Option<Id>,
    /// Relative to the parent (ignored inside auto-layout unless `absolute`).
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default = "hundred")]
    pub width: f64,
    #[serde(default = "hundred")]
    pub height: f64,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "one")]
    pub opacity: f64,
    /// Degrees, clockwise, about the centre of the box.
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub sizing: Sizing,
    /// Opt out of the parent's auto-layout and keep x/y.
    #[serde(default)]
    pub absolute: bool,
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "Record<string, unknown>"))]
    pub meta: BTreeMap<String, Value>,
    /// Token bindings: property path (e.g. `fills.0.color`) to variable id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub bindings: Option<BTreeMap<String, String>>,
}

/// Fills, strokes and effects of shapes, text, frames and images.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Visual {
    #[serde(default)]
    pub fills: Vec<Paint>,
    #[serde(default)]
    pub strokes: Vec<Stroke>,
    #[serde(default)]
    pub effects: Vec<Effect>,
}
