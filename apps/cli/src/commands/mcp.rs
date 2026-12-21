use archa_api::Api;

use super::Result;
use crate::cli::McpCommand;

/// Alias for the standalone `archa-mcp` binary (same server, same shared database).
pub fn run(cmd: &McpCommand, api: Api) -> Result {
    let McpCommand::Serve = cmd;
    archa_mcp::serve_stdio(api)?;
    Ok(())
}
