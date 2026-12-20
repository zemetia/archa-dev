use std::{
    fs,
    path::{Path, PathBuf},
};

use archa_models::Document;

use crate::{
    ExportError, ExportFormat, ExportJob, ExportOutcome, ExportPhase, ExportProgress,
    ExportQuality, QualityPreset, Result, pdf, png, svg,
};

/// Renders `doc` to bytes in memory. For tests and small previews only: real exports use [`export_to_file`] so large
/// documents never travel through memory-to-IPC copies.
pub fn export(doc: &Document, format: ExportFormat, preset: QualityPreset) -> Result<Vec<u8>> {
    render(doc, format, preset, &ExportJob::detached(), &mut |_| {})
}

/// Renders `doc` and writes it to `out` (through a `.part` file and a rename, so a cancelled or failed job leaves no
/// half-written export). Reports progress for `job` and stops early once `job` is cancelled.
pub fn export_to_file(
    doc: &Document,
    format: ExportFormat,
    preset: QualityPreset,
    out: &Path,
    job: &ExportJob,
    on_progress: &mut dyn FnMut(ExportProgress),
) -> Result<ExportOutcome> {
    let bytes = render(doc, format, preset, job, on_progress)?;
    job.check()?;
    write_atomic(out, &bytes)?;
    on_progress(ExportProgress::new(&job.id, ExportPhase::Finish, 1, 1));
    Ok(ExportOutcome {
        path: out.display().to_string(),
        bytes: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
    })
}

/// `Load` is reported before rendering; renderers report `Images` and `Page` themselves once they are ported.
fn render(
    doc: &Document,
    format: ExportFormat,
    preset: QualityPreset,
    job: &ExportJob,
    on_progress: &mut dyn FnMut(ExportProgress),
) -> Result<Vec<u8>> {
    let quality = ExportQuality::from_preset(preset);
    on_progress(ExportProgress::new(&job.id, ExportPhase::Load, 0, 1));
    job.check()?;
    match format {
        ExportFormat::Pdf => pdf::render(doc, &quality, job, on_progress),
        ExportFormat::Svg => svg::render(doc),
        ExportFormat::Png => png::render(doc, &quality, job, on_progress),
    }
}

fn write_atomic(out: &Path, bytes: &[u8]) -> Result<()> {
    let io = |e: std::io::Error| ExportError::Io {
        path: out.display().to_string(),
        reason: e.to_string(),
    };
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir).map_err(io)?;
    }
    let mut part = out.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    fs::write(&part, bytes).map_err(io)?;
    fs::rename(&part, out).map_err(io)
}
