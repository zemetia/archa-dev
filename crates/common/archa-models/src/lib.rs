//! The document model shared by the shell, CLI, MCP server and (via generated types) the UI.
//!
//! Faithful to the Electron app's `.archa` model (see `docs/knowledge/legacy-document-format.md`): a flat `nodes`
//! map of 12 node types, pages, variables and comments, in the same JSON shape.

mod document;
mod error;
mod layout;
mod node;
mod ops;
mod report;
mod style;
mod text;
mod unknown;
mod variables;

pub use document::{
    Document, DocumentMeta, DocumentSource, DocumentSummary, FORMAT_VERSION, PageRef, created_with,
};
pub use error::ModelError;
pub use layout::run_layout;
pub use node::{
    Align, Cap, ConnectorEnd, ConnectorNode, EllipseNode, EmbedNode, FillRule, FrameNode,
    GroupNode, ImageFit, ImageNode, Justify, Layout, LineCap, LineJoin, ListKind, Node, NodeBase,
    PageNode, PathNode, PolygonNode, RectNode, Routing, Side, StickyNode, TextAlign, TextCase,
    TextNode, TextSizing, Visual,
};
pub use ops::{ApplyResult, Op, apply_ops};
pub use report::ImportReport;
pub use style::{
    Blur, Color, Effect, GradientStop, Padding, Paint, PaintFit, Point, Shadow, Sizing, SizingMode,
    Stroke, StrokeAlign, ViewBox,
};
pub use text::{FontStyle, TextEffect, TextEffectKind, TextSpan};
pub use unknown::dropped_paths;
pub use variables::{Comment, CommentMessage, Variable};
