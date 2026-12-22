//! Export pipeline. The Electron app prints HTML through Chromium; here each format becomes a real
//! renderer, ported in the order described in docs/blueprint/04-porting-order.md.
//! Exports write the file themselves ([`export_to_file`]); only tests and previews use the in-memory [`export`].

mod color;
mod error;
mod format;
pub mod html;
mod job;
pub mod pdf;
mod pipeline;
pub mod png;
mod progress;
mod quality;
pub mod svg;

pub use error::{ExportError, Result};
pub use format::ExportFormat;
pub use html::{WebsiteWriteOptions, WebsiteWriteOutcome};
pub use job::ExportJob;
pub use pdf::fonts::FontResolver;
pub use pipeline::{
    AssetResolver, ExportOptions, ExportReport, export, export_to_file,
    export_to_file_with_options, export_with_options, export_with_report,
};
pub use progress::{ExportOutcome, ExportPhase, ExportProgress};
pub use quality::{ExportQuality, ImageFormatMode, QualityPreset};
