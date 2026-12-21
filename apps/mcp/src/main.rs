//! `archa-mcp`: the standalone MCP server (stdio). Point MCP clients (Claude Desktop, Cursor, ...) at this binary.
//! Proxies to the running desktop app over local IPC when available; otherwise falls back to headless mode on the
//! shared ArchaDev v2 data dir (`--data-dir` / `ARCHA_DATA_DIR` override).

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;

#[derive(Parser)]
#[command(name = "archa-mcp", version, about = "ArchaDev MCP server over stdio")]
struct Args {
    /// Data directory holding `archa.db` and `runtime/desktop.json` (default: the shared ArchaDev data dir).
    #[arg(long, value_name = "DIR")]
    data_dir: Option<PathBuf>,
}

fn run(args: &Args) -> Result<(), Box<dyn std::error::Error>> {
    archa_mcp::serve_stdio_in_dir(args.data_dir.as_deref())?;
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
