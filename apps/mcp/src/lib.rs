//! A minimal MCP server: `initialize`, `ping`, `tools/list`, `tools/call`.

mod error;
mod server;

pub use error::{McpError, Result};
pub use server::{McpServer, serve_stdio};
