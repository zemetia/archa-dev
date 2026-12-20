use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Parser, Debug)]
#[command(name = "archa", version, about = "ArchaDev command line")]
pub struct Cli {
    /// Data directory shared with the desktop app. Default: `$ARCHA_DATA_DIR`, else the per-OS app data folder.
    #[arg(long, global = true, value_name = "DIR")]
    pub data_dir: Option<PathBuf>,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Export a document file to PDF, SVG or PNG.
    Export(ExportArgs),
    /// AI agent commands.
    #[command(subcommand)]
    Agent(AgentCommand),
    /// MCP server for external agents.
    #[command(subcommand)]
    Mcp(McpCommand),
    /// Inspect or validate a document file.
    #[command(subcommand)]
    Doc(DocCommand),
}

#[derive(Args, Debug)]
pub struct ExportArgs {
    pub file: PathBuf,
    #[arg(long, value_enum)]
    pub format: Format,
    #[arg(long)]
    pub out: PathBuf,
    #[arg(long, value_enum, default_value = "standard")]
    pub quality: Quality,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
pub enum Format {
    Pdf,
    Svg,
    Png,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
pub enum Quality {
    Draft,
    Standard,
    Print,
}

#[derive(Subcommand, Debug)]
pub enum AgentCommand {
    /// Run the agent with a prompt.
    Run {
        prompt: String,
        #[arg(long)]
        model: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum McpCommand {
    /// Serve MCP over stdio.
    Serve,
}

#[derive(Subcommand, Debug)]
pub enum DocCommand {
    /// Print a summary of the document.
    Inspect { file: PathBuf },
    /// Exit 0 if the document is structurally valid.
    Validate { file: PathBuf },
}
