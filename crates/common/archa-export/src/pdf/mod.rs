//! Pure-Rust PDF renderer: vector shapes, selectable text, deduplicated & downsampled images,
//! FlateDecode level-9 content streams, exact xref table, progress events, and cooperative cancellation.

mod draw;
mod images;
mod writer;

use std::path::Path;

use archa_core::Id;
use archa_models::Document;

use crate::{ExportError, ExportJob, ExportPhase, ExportProgress, ExportQuality, Result};
use draw::PageBuilder;
use images::ImageCache;
use writer::{PdfPage, write_pdf};

const PX_TO_PT: f64 = 72.0 / 96.0;

/// Renders all visible top-level frames of `doc` as a single multi-page PDF.
pub fn render(
    doc: &Document,
    quality: &ExportQuality,
    job: &ExportJob,
    on_progress: &mut dyn FnMut(ExportProgress),
) -> Result<Vec<u8>> {
    let frames = doc.frames();
    if frames.is_empty() {
        return Err(ExportError::EmptyDocument);
    }
    let ids: Vec<Id> = frames
        .into_iter()
        .filter(|f| f.base().visible)
        .map(|f| f.id().clone())
        .collect();
    if ids.is_empty() {
        return Err(ExportError::EmptyDocument);
    }
    render_nodes(doc, &ids, quality, None, job, on_progress)
}

/// Renders the specified `node_ids` (in order) as PDF pages.
pub fn render_nodes(
    doc: &Document,
    node_ids: &[Id],
    quality: &ExportQuality,
    asset_dir: Option<&Path>,
    job: &ExportJob,
    on_progress: &mut dyn FnMut(ExportProgress),
) -> Result<Vec<u8>> {
    if node_ids.is_empty() {
        return Err(ExportError::EmptyDocument);
    }
    let total = u32::try_from(node_ids.len()).unwrap_or(u32::MAX);
    let mut cache = ImageCache::new();
    let mut pages = Vec::with_capacity(node_ids.len());

    for (idx, node_id) in node_ids.iter().enumerate() {
        job.check()?;
        let node = doc
            .node(node_id)
            .ok_or_else(|| ExportError::NodeNotFound(node_id.to_string()))?;
        let b = node.base();
        let width_pt = (b.width * PX_TO_PT).max(1.0);
        let height_pt = (b.height * PX_TO_PT).max(1.0);

        let mut builder = PageBuilder {
            doc,
            quality,
            asset_dir,
            cache: &mut cache,
            page_h_pt: height_pt,
            out: String::with_capacity(4096),
            images: Vec::new(),
            opacities: Vec::new(),
        };
        // Draw page relative to the frame's own origin (0, 0).
        builder.draw_node(node_id, -b.x, -b.y);

        pages.push(PdfPage {
            width_pt,
            height_pt,
            content: builder.out.into_bytes(),
            images: builder.images,
            opacities: builder.opacities,
        });

        let done = u32::try_from(idx + 1).unwrap_or(total);
        on_progress(ExportProgress::new(&job.id, ExportPhase::Page, done, total));
    }

    job.check()?;
    on_progress(ExportProgress::new(&job.id, ExportPhase::Finish, 0, 1));
    let bytes = write_pdf(
        &pages,
        &cache.images,
        Some(&doc.meta.name),
        quality.strip_metadata,
    );
    Ok(bytes)
}
