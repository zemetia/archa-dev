//! Export pipeline. The Electron app prints HTML through Chromium; here each format becomes a real
//! renderer, ported in the order described in docs/blueprint/04-porting-order.md.

mod error;
mod format;
pub mod pdf;
mod pipeline;
pub mod png;
mod progress;
mod quality;
pub mod svg;

pub use error::{ExportError, Result};
pub use format::ExportFormat;
pub use pipeline::{export, export_with_progress};
pub use progress::{ExportPhase, ExportProgress};
pub use quality::{ExportQuality, QualityPreset};
