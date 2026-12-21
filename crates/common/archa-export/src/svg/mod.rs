//! SVG renderer (stub).

use archa_models::Document;

use crate::{ExportError, Result};

pub fn render(doc: &Document) -> Result<Vec<u8>> {
    if doc.frames().is_empty() {
        return Err(ExportError::EmptyDocument);
    }
    Err(ExportError::NotImplemented("svg"))
}
