//! PDF renderer (stub).

use archa_models::Document;

use crate::{ExportError, ExportJob, ExportProgress, ExportQuality, Result};

pub fn render(
    doc: &Document,
    _quality: &ExportQuality,
    _job: &ExportJob,
    _on_progress: &mut dyn FnMut(ExportProgress),
) -> Result<Vec<u8>> {
    if doc.frames().is_empty() {
        return Err(ExportError::EmptyDocument);
    }
    Err(ExportError::NotImplemented("pdf"))
}
