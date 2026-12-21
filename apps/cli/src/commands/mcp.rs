use std::path::Path;

use super::Result;
use crate::cli::McpCommand;

/// Alias for the standalone `archa-mcp` binary (proxies to desktop if running, else headless on shared data dir).
pub fn run(cmd: &McpCommand, data_dir: Option<&Path>) -> Result {
    let McpCommand::Serve = cmd;
    archa_mcp::serve_stdio_in_dir(data_dir)?;
    Ok(())
}
