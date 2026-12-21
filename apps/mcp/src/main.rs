//! `archa-mcp`: the standalone MCP server (stdio). Point MCP clients (Claude Desktop, Cursor, ...) at this binary.
//! It opens the shared ArchaDev database (`--data-dir` / `ARCHA_DATA_DIR` override).

use std::path::PathBuf;
use std::process::ExitCode;

use archa_api::Api;
use clap::Parser;

#[derive(Parser)]
#[command(name = "archa-mcp", version, about = "ArchaDev MCP server over stdio")]
struct Args {
    /// Data directory holding `archa.db` (default: the shared ArchaDev data dir).
    #[arg(long, value_name = "DIR")]
    data_dir: Option<PathBuf>,
}

fn run(args: &Args) -> Result<(), Box<dyn std::error::Error>> {
    let api = match &args.data_dir {
        Some(dir) => Api::open_in_dir(dir)?,
        None => Api::open_default()?,
    };
    archa_mcp::serve_stdio(api)?;
    Ok(())
}

fn main() -> ExitCode {
    match run(&Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("archa-mcp: {e}");
            ExitCode::FAILURE
        }
    }
}
