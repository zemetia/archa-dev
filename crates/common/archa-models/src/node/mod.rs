//! The 12 node types of the Electron document format as one internally tagged enum.

mod base;
mod kinds;

use archa_core::Id;
use serde::{Deserialize, Serialize};

pub use base::{NodeBase, Visual};
pub use kinds::{
    Align, Cap, ConnectorEnd, ConnectorNode, EllipseNode, EmbedNode, FillRule, FrameNode,
    GroupNode, ImageFit, ImageNode, Justify, Layout, LineCap, LineJoin, ListKind, PageNode,
    PathNode, PolygonNode, RectNode, Routing, Side, StickyNode, TextAlign, TextCase, TextNode,
    TextSizing,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Node {
    Page(PageNode),
    Frame(FrameNode),
    Group(GroupNode),
    Rect(RectNode),
    Ellipse(EllipseNode),
    Text(TextNode),
    Polygon(PolygonNode),
    Path(PathNode),
    Image(ImageNode),
    Sticky(StickyNode),
    Embed(EmbedNode),
    Connector(ConnectorNode),
}

impl Node {
    #[must_use]
    pub fn base(&self) -> &NodeBase {
        match self {
            Self::Page(n) => &n.base,
            Self::Frame(n) => &n.base,
            Self::Group(n) => &n.base,
            Self::Rect(n) => &n.base,
            Self::Ellipse(n) => &n.base,
            Self::Text(n) => &n.base,
            Self::Polygon(n) => &n.base,
            Self::Path(n) => &n.base,
            Self::Image(n) => &n.base,
            Self::Sticky(n) => &n.base,
            Self::Embed(n) => &n.base,
            Self::Connector(n) => &n.base,
        }
    }

    pub fn base_mut(&mut self) -> &mut NodeBase {
        match self {
            Self::Page(n) => &mut n.base,
            Self::Frame(n) => &mut n.base,
            Self::Group(n) => &mut n.base,
            Self::Rect(n) => &mut n.base,
            Self::Ellipse(n) => &mut n.base,
            Self::Text(n) => &mut n.base,
            Self::Polygon(n) => &mut n.base,
            Self::Path(n) => &mut n.base,
            Self::Image(n) => &mut n.base,
            Self::Sticky(n) => &mut n.base,
            Self::Embed(n) => &mut n.base,
            Self::Connector(n) => &mut n.base,
        }
    }

    #[must_use]
    pub fn id(&self) -> &Id {
        &self.base().id
    }

    /// Child ids for the container types (page, frame, group); empty for the rest.
    #[must_use]
    pub fn children(&self) -> &[Id] {
        match self {
            Self::Page(n) => &n.children,
            Self::Frame(n) => &n.children,
            Self::Group(n) => &n.children,
            _ => &[],
        }
    }

    /// Mutable child ids for container types (`page`, `frame`, `group`).
    pub fn children_mut(&mut self) -> Option<&mut Vec<Id>> {
        match self {
            Self::Page(n) => Some(&mut n.children),
            Self::Frame(n) => Some(&mut n.children),
            Self::Group(n) => Some(&mut n.children),
            _ => None,
        }
    }

    /// The wire name of the node type (`"frame"`, `"text"`, ...).
    #[must_use]
    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Page(_) => "page",
            Self::Frame(_) => "frame",
            Self::Group(_) => "group",
            Self::Rect(_) => "rect",
            Self::Ellipse(_) => "ellipse",
            Self::Text(_) => "text",
            Self::Polygon(_) => "polygon",
            Self::Path(_) => "path",
            Self::Image(_) => "image",
            Self::Sticky(_) => "sticky",
            Self::Embed(_) => "embed",
            Self::Connector(_) => "connector",
        }
    }

    #[must_use]
    pub const fn is_container(&self) -> bool {
        matches!(self, Self::Page(_) | Self::Frame(_) | Self::Group(_))
    }

    /// A new empty page root.
    #[must_use]
    pub fn page(id: Id, name: impl Into<String>) -> Self {
        Self::Page(PageNode {
            base: NodeBase::new(id, name),
            children: Vec::new(),
        })
    }

    /// A new frame with the zod defaults, at the given box.
    #[must_use]
    pub fn frame(
        id: Id,
        name: impl Into<String>,
        parent: Id,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    ) -> Self {
        let mut base = NodeBase::new(id, name);
        base.parent_id = Some(parent);
        (base.x, base.y, base.width, base.height) = (x, y, width, height);
        Self::Frame(FrameNode {
            base,
            visual: Visual::default(),
            children: Vec::new(),
            corner_radius: 0.0,
            clip: true,
            layout: Layout::None,
            gap: 0.0,
            padding: crate::style::Padding::default(),
            align: Align::Start,
            justify: Justify::Start,
            wrap: 0,
            line_gap: None,
        })
    }
}

impl NodeBase {
    /// Base with the zod defaults (box 100x100, visible, opacity 1).
    #[must_use]
    pub fn new(id: Id, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            parent_id: None,
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 100.0,
            visible: true,
            locked: false,
            opacity: 1.0,
            rotation: 0.0,
            sizing: crate::style::Sizing::default(),
            absolute: false,
            meta: std::collections::BTreeMap::new(),
            bindings: None,
        }
    }
}
