use std::io::{stdin, stdout};
use std::sync::Arc;

use archa_api::Api;
use archa_mcp::McpServer;

use super::Result;
use crate::cli::McpCommand;

pub fn run(cmd: &McpCommand, api: Api) -> Result {
    let McpCommand::Serve = cmd;
    McpServer::new(Arc::new(api)).serve(stdin().lock(), stdout().lock())?;
    Ok(())
}
