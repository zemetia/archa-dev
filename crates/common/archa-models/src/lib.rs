//! The document model shared by the shell, CLI, MCP server and (via generated types) the UI.

mod document;
mod error;
mod geometry;
mod node;
mod slide;

pub use document::{Document, DocumentSummary, FORMAT_VERSION};
pub use error::ModelError;
pub use geometry::Rect;
pub use node::{HtmlNode, Node, NodeKind};
pub use slide::Slide;
