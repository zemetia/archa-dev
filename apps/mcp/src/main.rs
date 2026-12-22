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
    /// Bind document-scoped tool calls to this document (id, .archa path, or name) when omitted from tool arguments.
    /// Falls back to `ARCHA_DOC_ID`.
    #[arg(long, value_name = "DOC")]
    doc: Option<String>,
    /// Agent identity (e.g. `claude`, `agy`, `codex`). Falls back to `ARCHA_AGENT`.
    #[arg(long, value_name = "AGENT")]
    agent: Option<String>,
    /// Worker/thread identity (e.g. `worker-...`). Falls back to `ARCHA_THREAD_ID`.
    #[arg(long, value_name = "THREAD")]
    thread: Option<String>,
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn non_empty_opt(opt: Option<&str>) -> Option<String> {
    opt.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn run(args: &Args) -> Result<(), Box<dyn std::error::Error>> {
    let binding = archa_mcp::ServerBinding {
        doc: non_empty_opt(args.doc.as_deref()).or_else(|| non_empty_env("ARCHA_DOC_ID")),
        agent: non_empty_opt(args.agent.as_deref()).or_else(|| non_empty_env("ARCHA_AGENT")),
        thread_id: non_empty_opt(args.thread.as_deref())
            .or_else(|| non_empty_env("ARCHA_THREAD_ID")),
    };
    archa_mcp::serve_stdio_in_dir_with_binding(args.data_dir.as_deref(), binding)?;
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
