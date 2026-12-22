//! Pure-Rust PDF renderer: vector shapes, vector gradients (axial/radial shadings),
//! selectable wrapped text with subsetted embedded Type0/CID fonts (and Base-14 fallback with warnings),
//! SVG path geometry, rotation, shadows, transparency groups, deduplicated & aspect-preserving downsampled images,
//! FlateDecode level-9 content streams, exact xref table, progress events, and cooperative cancellation.

mod draw;
pub mod fonts;
mod images;
mod path;
mod shadow;
pub(crate) mod text;
mod writer;

use std::path::{Path, PathBuf};

use archa_core::Id;
use archa_models::{Document, FontStyle, Node, Paint};

use crate::pipeline::{AssetResolver, ExportReport};
use crate::{ExportError, ExportJob, ExportPhase, ExportProgress, ExportQuality, Result};
use draw::PageBuilder;
use fonts::{FontRegistry, FontResolver};
use images::ImageCache;
use text::display_lines;
use writer::{PdfFormGroup, PdfPage, PdfShading, write_pdf};

const PX_TO_PT: f64 = 72.0 / 96.0;

/// Renders all visible top-level frames of `doc` as a single multi-page PDF.
pub fn render(
    doc: &Document,
    quality: &ExportQuality,
    job: &ExportJob,
    on_progress: &mut dyn FnMut(ExportProgress),
) -> Result<Vec<u8>> {
    render_with_resolver(doc, quality, None, None, job, on_progress)
}

/// Renders all visible top-level frames of `doc`, resolving `asset:` images via `asset_dir` / `asset_resolver`.
pub fn render_with_resolver(
    doc: &Document,
    quality: &ExportQuality,
    asset_dir: Option<&Path>,
    asset_resolver: Option<AssetResolver<'_>>,
    job: &ExportJob,
    on_progress: &mut dyn FnMut(ExportProgress),
) -> Result<Vec<u8>> {
    render_with_report(
        doc,
        None,
        quality,
        asset_dir,
        asset_resolver,
        &[],
        None,
        job,
        on_progress,
    )
    .map(|r| r.bytes)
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
    render_nodes_with_resolver(doc, node_ids, quality, asset_dir, None, job, on_progress)
}

/// Renders the specified `node_ids` (in order) as PDF pages with optional `asset:` resolver.
pub fn render_nodes_with_resolver(
    doc: &Document,
    node_ids: &[Id],
    quality: &ExportQuality,
    asset_dir: Option<&Path>,
    asset_resolver: Option<AssetResolver<'_>>,
    job: &ExportJob,
    on_progress: &mut dyn FnMut(ExportProgress),
) -> Result<Vec<u8>> {
    render_with_report(
        doc,
        Some(node_ids),
        quality,
        asset_dir,
        asset_resolver,
        &[],
        None,
        job,
        on_progress,
    )
    .map(|r| r.bytes)
}

/// Renders PDF pages with custom font directories/resolver and returns both bytes and non-fatal warnings.
#[allow(clippy::too_many_arguments)]
pub fn render_with_report(
    doc: &Document,
    node_ids: Option<&[Id]>,
    quality: &ExportQuality,
    asset_dir: Option<&Path>,
    asset_resolver: Option<AssetResolver<'_>>,
    font_dirs: &[PathBuf],
    font_resolver: Option<FontResolver<'_>>,
    job: &ExportJob,
    on_progress: &mut dyn FnMut(ExportProgress),
) -> Result<ExportReport> {
    let owned_ids: Vec<Id>;
    let target_ids: &[Id] = if let Some(ids) = node_ids {
        if ids.is_empty() {
            return Err(ExportError::EmptyDocument);
        }
        ids
    } else {
        let frames = doc.frames();
        if frames.is_empty() {
            return Err(ExportError::EmptyDocument);
        }
        owned_ids = frames
            .into_iter()
            .filter(|f| f.base().visible)
            .map(|f| f.id().clone())
            .collect();
        if owned_ids.is_empty() {
            return Err(ExportError::EmptyDocument);
        }
        &owned_ids
    };

    let total_pages = u32::try_from(target_ids.len()).unwrap_or(u32::MAX);
    let total_images = count_images(doc, target_ids);
    let mut cache = ImageCache::new();
    let mut fonts = FontRegistry::new(font_dirs, font_resolver);
    let mut warnings: Vec<String> = Vec::new();
    let mut shadings: Vec<PdfShading> = Vec::new();
    let mut forms: Vec<PdfFormGroup> = Vec::new();
    let mut images_done = 0u32;
    let mut pages = Vec::with_capacity(target_ids.len());

    // Pre-pass: register every character used across selected nodes so exact glyph subsets are built upfront.
    collect_font_chars(doc, target_ids, &mut fonts);
    fonts.finalize();

    for (idx, node_id) in target_ids.iter().enumerate() {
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
            asset_resolver,
            cache: &mut cache,
            fonts: &mut fonts,
            warnings: &mut warnings,
            shadings: &mut shadings,
            forms: &mut forms,
            job,
            on_progress,
            total_images,
            images_done,
            page_h_pt: height_pt,
            page_w_pt: width_pt,
            out: String::with_capacity(4096),
            images: Vec::new(),
            opacities: Vec::new(),
            shading_refs: Vec::new(),
            form_refs: Vec::new(),
        };
        // Draw page relative to the frame's own origin (0, 0).
        builder.draw_node(node_id, -b.x, -b.y)?;
        images_done = builder.images_done;

        pages.push(PdfPage {
            width_pt,
            height_pt,
            content: builder.out.into_bytes(),
            images: builder.images,
            opacities: builder.opacities,
            shadings: builder.shading_refs,
            forms: builder.form_refs,
        });

        let done = u32::try_from(idx + 1).unwrap_or(total_pages);
        on_progress(ExportProgress::new(
            &job.id,
            ExportPhase::Page,
            done,
            total_pages,
        ));
    }

    job.check()?;
    on_progress(ExportProgress::new(&job.id, ExportPhase::Finish, 0, 1));
    let bytes = write_pdf(
        &pages,
        fonts.embedded_fonts(),
        &fonts.used_base14,
        &cache.images,
        &shadings,
        &forms,
        Some(&doc.meta.name),
        quality.strip_metadata,
    );
    let mut all_warnings = fonts.warnings;
    all_warnings.extend(warnings);
    Ok(ExportReport {
        bytes,
        warnings: all_warnings,
    })
}

fn collect_font_chars(doc: &Document, node_ids: &[Id], fonts: &mut FontRegistry<'_>) {
    fn visit(doc: &Document, id: &Id, fonts: &mut FontRegistry<'_>) {
        let Some(node) = doc.node(id) else {
            return;
        };
        if !node.base().visible {
            return;
        }
        match node {
            Node::Text(t) => {
                let paras = display_lines(&t.text, t.text_case, t.list);
                for p in &paras {
                    fonts.register_text(&t.font_family, t.font_weight, t.font_style, p);
                }
            }
            Node::Sticky(s) => {
                if !s.text.is_empty() {
                    fonts.register_text("Inter", 400, FontStyle::Normal, &s.text);
                }
            }
            Node::Frame(f) => {
                for c in &f.children {
                    visit(doc, c, fonts);
                }
            }
            Node::Group(g) => {
                for c in &g.children {
                    visit(doc, c, fonts);
                }
            }
            Node::Page(p) => {
                for c in &p.children {
                    visit(doc, c, fonts);
                }
            }
            _ => {}
        }
    }
    for id in node_ids {
        visit(doc, id, fonts);
    }
}

fn count_images(doc: &Document, node_ids: &[Id]) -> u32 {
    fn visit(doc: &Document, id: &Id, count: &mut u32) {
        let Some(node) = doc.node(id) else {
            return;
        };
        if !node.base().visible {
            return;
        }
        match node {
            Node::Image(_) => *count = count.saturating_add(1),
            Node::Frame(f) => {
                *count = count.saturating_add(count_image_paints(&f.visual.fills));
                for c in &f.children {
                    visit(doc, c, count);
                }
            }
            Node::Group(g) => {
                for c in &g.children {
                    visit(doc, c, count);
                }
            }
            Node::Page(p) => {
                for c in &p.children {
                    visit(doc, c, count);
                }
            }
            Node::Rect(r) => *count = count.saturating_add(count_image_paints(&r.visual.fills)),
            Node::Ellipse(e) => *count = count.saturating_add(count_image_paints(&e.visual.fills)),
            Node::Polygon(p) => *count = count.saturating_add(count_image_paints(&p.visual.fills)),
            Node::Path(p) => *count = count.saturating_add(count_image_paints(&p.visual.fills)),
            Node::Sticky(s) => *count = count.saturating_add(count_image_paints(&s.visual.fills)),
            _ => {}
        }
    }
    let mut count = 0u32;
    for id in node_ids {
        visit(doc, id, &mut count);
    }
    count
}

fn count_image_paints(fills: &[Paint]) -> u32 {
    u32::try_from(
        fills
            .iter()
            .filter(|p| matches!(p, Paint::Image { visible: true, .. }))
            .count(),
    )
    .unwrap_or(u32::MAX)
}
