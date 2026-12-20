use archa_api::{Api, dto::AgentRunRequest};

use super::Result;
use crate::cli::AgentCommand;

pub fn run(cmd: AgentCommand, api: &Api) -> Result {
    let AgentCommand::Run { prompt, model } = cmd;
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
