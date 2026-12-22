use std::{
    fs,
    path::{Path, PathBuf},
};

use archa_core::Id;
use archa_models::Document;

use crate::{
    ExportError, ExportFormat, ExportJob, ExportOutcome, ExportPhase, ExportProgress,
    ExportQuality, QualityPreset, Result, pdf, png, svg,
};

/// Callback used to resolve `asset:` image URIs from storage (for example `.archa` companion folders).
pub type AssetResolver<'a> = &'a dyn Fn(&str) -> std::result::Result<Vec<u8>, String>;

/// Per-export options overriding defaults (selection/range, Advanced quality, asset resolution).
#[derive(Default)]
pub struct ExportOptions<'a> {
    /// When `Some`, export only these node IDs in order instead of all visible top-level frames.
    pub node_ids: Option<&'a [Id]>,
    /// When `Some`, use these exact quality settings instead of deriving them from `QualityPreset`.
    pub quality: Option<ExportQuality>,
    /// Optional directory for resolving `asset:` images when no `asset_resolver` is supplied.
    pub asset_dir: Option<&'a Path>,
    /// Optional custom resolver for `asset:` images (used by `archa-api` for opened `.archa` files).
    pub asset_resolver: Option<AssetResolver<'a>>,
}

/// Renders `doc` to bytes in memory. For tests and small previews only: real exports use [`export_to_file`] so large
/// documents never travel through memory-to-IPC copies.
pub fn export(doc: &Document, format: ExportFormat, preset: QualityPreset) -> Result<Vec<u8>> {
    render(
        doc,
        format,
        preset,
        &ExportOptions::default(),
        &ExportJob::detached(),
        &mut |_| {},
    )
}

/// Renders `doc` to bytes in memory with explicit [`ExportOptions`].
pub fn export_with_options(
    doc: &Document,
    format: ExportFormat,
    preset: QualityPreset,
    options: &ExportOptions<'_>,
) -> Result<Vec<u8>> {
    render(
        doc,
        format,
        preset,
        options,
        &ExportJob::detached(),
        &mut |_| {},
    )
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
    export_to_file_with_options(
        doc,
        format,
        preset,
        &ExportOptions::default(),
        out,
        job,
        on_progress,
    )
}

/// Renders `doc` with [`ExportOptions`] and writes it atomically to `out`.
pub fn export_to_file_with_options(
    doc: &Document,
    format: ExportFormat,
    preset: QualityPreset,
    options: &ExportOptions<'_>,
    out: &Path,
    job: &ExportJob,
    on_progress: &mut dyn FnMut(ExportProgress),
) -> Result<ExportOutcome> {
    let bytes = render(doc, format, preset, options, job, on_progress)?;
    job.check()?;
    write_atomic(out, &bytes)?;
    on_progress(ExportProgress::new(&job.id, ExportPhase::Finish, 1, 1));
    Ok(ExportOutcome {
        path: out.display().to_string(),
        bytes: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
    })
}

fn render(
    doc: &Document,
    format: ExportFormat,
    preset: QualityPreset,
    options: &ExportOptions<'_>,
    job: &ExportJob,
    on_progress: &mut dyn FnMut(ExportProgress),
) -> Result<Vec<u8>> {
    let quality = options
        .quality
        .unwrap_or_else(|| ExportQuality::from_preset(preset));
    on_progress(ExportProgress::new(&job.id, ExportPhase::Load, 0, 1));
    job.check()?;
    match format {
        ExportFormat::Pdf => {
            if let Some(ids) = options.node_ids {
                pdf::render_nodes_with_resolver(
                    doc,
                    ids,
                    &quality,
                    options.asset_dir,
                    options.asset_resolver,
                    job,
                    on_progress,
                )
            } else {
                pdf::render_with_resolver(
                    doc,
                    &quality,
                    options.asset_dir,
                    options.asset_resolver,
                    job,
                    on_progress,
                )
            }
        }
        ExportFormat::Svg => {
            if let Some([first, ..]) = options.node_ids {
                Ok(svg::render_node(doc, first)?.into_bytes())
            } else if options.node_ids.is_some() {
                Err(ExportError::EmptyDocument)
            } else {
                svg::render(doc)
            }
        }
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
