//! PNG renderer (stub).

use archa_models::Document;

use crate::{ExportError, ExportQuality, Result};

pub fn render(doc: &Document, _quality: &ExportQuality) -> Result<Vec<u8>> {
    if doc.frames.is_empty() {
        return Err(ExportError::EmptyDocument);
    }
    Err(ExportError::NotImplemented("png"))
}
