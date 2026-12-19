use archa_api::{Api, dto::AgentRunRequest};

use super::Result;
use crate::cli::AgentCommand;

pub fn run(cmd: AgentCommand) -> Result {
    let AgentCommand::Run { prompt, model } = cmd;
    let api = Api::in_memory()?;
    println!(
        "{}",
        api.run_agent(&AgentRunRequest {
            prompt,
            model,
            document: None
        })?
    );
    Ok(())
}
