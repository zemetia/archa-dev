use std::io::{stdin, stdout};
use std::sync::Arc;

use archa_api::Api;
use archa_mcp::McpServer;

use super::Result;
use crate::cli::McpCommand;

pub fn run(cmd: &McpCommand) -> Result {
    let McpCommand::Serve = cmd;
    let server = McpServer::new(Arc::new(Api::in_memory()?));
    server.serve(stdin().lock(), stdout().lock())?;
    Ok(())
}
