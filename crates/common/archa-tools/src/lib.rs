//! Agent tools. A tool is a named function from JSON input to JSON output over a document.

pub mod browser;
pub mod builtin;
pub mod capture;
mod error;
mod registry;
pub mod url;

pub use browser::{BrowserControl, NoBrowser};
pub use error::{Result, ToolError};
pub use registry::{Tool, ToolContext, ToolInfo, ToolRegistry, ToolScope, doc_property};
