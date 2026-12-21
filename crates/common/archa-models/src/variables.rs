//! Document-level data that is not a node: design variables and review comments.

use archa_core::Id;
use serde::{Deserialize, Serialize};

use crate::style::Color;

/// A design token. `name` is a slash path such as `color/accent`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Variable {
    Color { id: Id, name: String, value: Color },
    Number { id: Id, name: String, value: f64 },
    String { id: Id, name: String, value: String },
}

impl Variable {
    #[must_use]
    pub const fn id(&self) -> &Id {
        match self {
            Self::Color { id, .. } | Self::Number { id, .. } | Self::String { id, .. } => id,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct CommentMessage {
    pub id: Id,
    /// Display name.
    pub author: String,
    pub text: String,
    /// Timestamp (Unix milliseconds in the old app).
    pub ts: f64,
}

/// A review pin. With `node_id`, x/y are an offset from the node's top-left; without, page coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    pub id: Id,
    #[serde(default)]
    pub node_id: Option<Id>,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub resolved: bool,
    pub messages: Vec<CommentMessage>,
}
