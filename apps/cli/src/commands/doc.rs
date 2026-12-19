use archa_api::Api;

use super::Result;
use crate::cli::DocCommand;

pub fn run(cmd: DocCommand) -> Result {
    match cmd {
        DocCommand::Inspect { file } => {
            let doc = Api::parse_document(&std::fs::read_to_string(file)?)?;
            println!("{}", serde_json::to_string_pretty(&Api::inspect(&doc))?);
        }
        DocCommand::Validate { file } => {
            Api::parse_document(&std::fs::read_to_string(file)?)?;
            println!("ok");
        }
    }
    Ok(())
}
