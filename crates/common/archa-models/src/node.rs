use archa_core::Id;
use serde::{Deserialize, Serialize};

use crate::Rect;

/// Raw HTML/CSS block (the "HTML node"); rendered in a sandboxed surface by the UI.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct HtmlNode {
    pub html: String,
    pub css: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
#[cfg_attr(feature = "ts", ts(export))]
pub enum NodeKind {
    Frame,
    Rectangle,
    Ellipse,
    Text { content: String },
    Image { asset: String },
    Html(HtmlNode),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Node {
    pub id: Id,
    pub name: String,
    pub kind: NodeKind,
    pub bounds: Rect,
    pub children: Vec<Node>,
}

impl Node {
    #[must_use]
    pub fn frame(name: impl Into<String>, bounds: Rect) -> Self {
        Self {
            id: Id::new(),
            name: name.into(),
            kind: NodeKind::Frame,
            bounds,
            children: Vec::new(),
        }
    }

    /// This node and all descendants, depth first.
    pub fn walk<'a>(&'a self, out: &mut Vec<&'a Node>) {
        out.push(self);
        for child in &self.children {
            child.walk(out);
        }
    }
}
