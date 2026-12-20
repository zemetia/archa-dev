use archa_models::Document;

use crate::{
    ExportFormat, ExportPhase, ExportProgress, ExportQuality, QualityPreset, Result, pdf, png, svg,
};

/// Renders `doc` to bytes in `format`.
pub fn export(doc: &Document, format: ExportFormat, preset: QualityPreset) -> Result<Vec<u8>> {
    export_with_progress(doc, format, preset, &mut |_| {})
}

/// Like [`export`], reporting progress. `Load` is reported before rendering and `Finish` after a
/// successful render; renderers report `Images` and `Page` themselves once they are ported.
pub fn export_with_progress(
    doc: &Document,
    format: ExportFormat,
    preset: QualityPreset,
    on_progress: &mut dyn FnMut(ExportProgress),
) -> Result<Vec<u8>> {
    let quality = ExportQuality::from_preset(preset);
    on_progress(ExportProgress::new(ExportPhase::Load, 0, 1));
    let bytes = match format {
        ExportFormat::Pdf => pdf::render(doc, &quality, on_progress)?,
        ExportFormat::Svg => svg::render(doc)?,
        ExportFormat::Png => png::render(doc, &quality, on_progress)?,
    };
    on_progress(ExportProgress::new(ExportPhase::Finish, 1, 1));
    Ok(bytes)
}
