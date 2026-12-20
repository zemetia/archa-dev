//! One module per top-level command; each is a few lines over `archa-api`.

mod agent;
mod doc;
mod export;
mod mcp;

use std::path::Path;

use archa_api::Api;

use crate::cli::{Cli, Command};

/// CLI failure with a process exit code: 1 = failed, 2 = not implemented yet.
#[derive(Debug)]
pub struct CliError {
    message: String,
    code: u8,
}

impl CliError {
    pub fn exit_code(&self) -> u8 {
        self.code
    }
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<archa_api::ApiError> for CliError {
    fn from(e: archa_api::ApiError) -> Self {
        let code = if e.code() == "not_implemented" { 2 } else { 1 };
        Self {
            message: e.to_string(),
            code,
        }
    }
}

impl From<std::io::Error> for CliError {
    fn from(e: std::io::Error) -> Self {
        Self {
            message: e.to_string(),
            code: 1,
        }
    }
}

impl From<archa_mcp::McpError> for CliError {
    fn from(e: archa_mcp::McpError) -> Self {
        Self {
            message: e.to_string(),
            code: 1,
        }
    }
}

impl From<serde_json::Error> for CliError {
    fn from(e: serde_json::Error) -> Self {
        Self {
            message: e.to_string(),
            code: 1,
        }
    }
}

pub type Result<T = ()> = std::result::Result<T, CliError>;

/// Opens the database the desktop app uses (same file, same data dir rules), or the one in `--data-dir`.
fn open_api(data_dir: Option<&Path>) -> Result<Api> {
    Ok(match data_dir {
        Some(dir) => Api::open_in_dir(dir)?,
        None => Api::open_default()?,
    })
}

pub fn run(cli: Cli) -> Result {
    let dir = cli.data_dir.as_deref();
    match cli.command {
        Command::Export(args) => export::run(&args),
        Command::Agent(cmd) => agent::run(cmd, &open_api(dir)?),
        Command::Mcp(cmd) => mcp::run(&cmd, open_api(dir)?),
        Command::Doc(cmd) => doc::run(cmd),
    }
}
