//! Export pipeline. The Electron app prints HTML through Chromium; here each format becomes a real
//! renderer, ported in the order described in docs/blueprint/04-porting-order.md.

mod error;
pub mod pdf;
pub mod png;
mod quality;
pub mod svg;

use archa_models::Document;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use error::{ExportError, Result};
pub use quality::{ExportQuality, QualityPreset};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ExportFormat {
    Pdf,
    Svg,
    Png,
}

/// Renders `doc` to bytes in `format`.
pub fn export(doc: &Document, format: ExportFormat, preset: QualityPreset) -> Result<Vec<u8>> {
    let quality = ExportQuality::from_preset(preset);
    match format {
        ExportFormat::Pdf => pdf::render(doc, &quality),
        ExportFormat::Svg => svg::render(doc),
        ExportFormat::Png => png::render(doc, &quality),
    }
}
