//! A minimal MCP server: `initialize`, `ping`, `tools/list`, `tools/call`.
//! Proxies to the running desktop app over local IPC when available; falls back to headless mode on the shared data dir.

mod error;
mod server;

pub use error::{McpError, Result};
pub use server::{
    McpServer, ServerBinding, serve_stdio, serve_stdio_in_dir, serve_stdio_in_dir_with_binding,
};
