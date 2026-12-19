//! Agent tools. A tool is a named function from JSON input to JSON output over a document.

pub mod builtin;
mod error;
mod registry;

pub use error::{Result, ToolError};
pub use registry::{Tool, ToolContext, ToolInfo, ToolRegistry};
