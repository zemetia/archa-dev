//! Application API. Everything the UI, CLI and MCP can do is a method on [`Api`].
//! Keep methods small and domain-free: validate, call a domain crate, map the error.

mod api;
mod error;

pub mod dto;

pub use api::Api;
pub use error::{ApiError, Result};

// Callers (apps/desktop, apps/cli, archa-mcp) depend on this crate only; they get these re-exported.
pub use archa_core::Id;
pub use archa_export::{ExportFormat, ExportPhase, ExportProgress, QualityPreset};
pub use archa_models::{self as models, Document, DocumentSummary};
pub use archa_tools::ToolInfo;
