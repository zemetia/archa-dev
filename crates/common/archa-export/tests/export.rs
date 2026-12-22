use std::time::Instant;

use archa_core::{CancelToken, Id, JobId};
use archa_export::{
    ExportError, ExportFormat, ExportJob, ExportPhase, ExportQuality, QualityPreset, export,
    export_to_file, svg,
};
use archa_models::{
    Color, Document, ImageFit, ImageNode, Node, NodeBase, Paint, RectNode, TextAlign, TextNode,
    TextSizing, Visual,
};
use base64::Engine as _;
use image::{Rgb, RgbImage};

fn white_fill() -> Vec<Paint> {
    vec![Paint::Solid {
        color: Color {
            l: 1.0,
            c: 0.0,
            h: 0.0,
            a: 1.0,
        },
        visible: true,
    }]
}

fn doc_with_a_frame() -> Document {
    let mut doc = Document::new("d");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    doc.nodes.insert(
        fid.clone(),
        Node::frame(fid.clone(), "f", root.clone(), 0.0, 0.0, 595.0, 842.0),
    );
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }
    doc
}

/// Builds a synthetic 6-page A4 document where every page contains a large high-res photo
/// (reproducing the scenario that previously produced ~100 MB uncompressed PDFs in Chromium).
#[allow(clippy::too_many_lines, clippy::cast_possible_truncation)]
fn six_page_photo_doc() -> Document {
    // Generate a 1600x1000 smooth gradient + texture PNG (~4.8 MB raw RGB pixels per photo).
    let mut img = RgbImage::new(1600, 1000);
    for (x, y, px) in img.enumerate_pixels_mut() {
        let r = ((x * 255) / 1600) as u8;
        let g = ((y * 255) / 1000) as u8;
        let b = (((x + y) * 127) / 2600) as u8;
        *px = Rgb([r, g, b]);
    }
    let mut png_bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut png_bytes);
    img.write_to(&mut cursor, image::ImageFormat::Png).unwrap();
    let shared_src = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&png_bytes)
    );

    let mut doc = Document::new("6-Page Portfolio");
    let root = doc.pages[0].root_id.clone();
    for i in 0..6 {
        let fid = Id::new();
        let mut frame = Node::frame(
            fid.clone(),
            format!("Page {}", i + 1),
            root.clone(),
            f64::from(i) * 850.0,
            0.0,
            794.0,
            1123.0,
        );
        if let Node::Frame(ref mut f) = frame {
            f.visual.fills = white_fill();
        }

        // Heading text
        let tid = Id::new();
        let mut tbase = NodeBase::new(tid.clone(), "Title");
        tbase.parent_id = Some(fid.clone());
        tbase.x = 48.0;
        tbase.y = 40.0;
        tbase.width = 698.0;
        tbase.height = 48.0;
        let title = Node::Text(TextNode {
            base: tbase,
            visual: Visual::default(),
            text: format!("Portfolio Page {} — ArchaDev PDF Benchmark", i + 1),
            font_family: "Helvetica".to_owned(),
            font_size: 28.0,
            font_weight: 700,
            font_style: archa_models::FontStyle::Normal,
            line_height: 1.2,
            letter_spacing: 0.0,
            text_align: TextAlign::Left,
            text_sizing: TextSizing::Fixed,
            underline: false,
            strikethrough: false,
            text_case: archa_models::TextCase::None,
            list: archa_models::ListKind::None,
            spans: Vec::new(),
            text_effect: None,
            curve: 0.0,
        });

        // Large shared hero image on every page
        let iid = Id::new();
        let mut ibase = NodeBase::new(iid.clone(), "Hero Photo");
        ibase.parent_id = Some(fid.clone());
        ibase.x = 48.0;
        ibase.y = 120.0;
        ibase.width = 698.0;
        ibase.height = 436.0;
        let photo = Node::Image(ImageNode {
            base: ibase,
            visual: Visual::default(),
            src: shared_src.clone(),
            fit: ImageFit::Crop,
            corner_radius: 12.0,
        });

        // Vector accent bar
        let rid = Id::new();
        let mut rbase = NodeBase::new(rid.clone(), "Accent");
        rbase.parent_id = Some(fid.clone());
        rbase.x = 48.0;
        rbase.y = 580.0;
        rbase.width = 698.0;
        rbase.height = 6.0;
        let rect = Node::Rect(RectNode {
            base: rbase,
            visual: Visual {
                fills: vec![Paint::Solid {
                    color: Color {
                        l: 0.62,
                        c: 0.21,
                        h: 255.0,
                        a: 1.0,
                    },
                    visible: true,
                }],
                ..Visual::default()
            },
            corner_radius: 3.0,
        });

        if let Node::Frame(ref mut f) = frame {
            f.children = vec![tid.clone(), iid.clone(), rid.clone()];
        }
        doc.nodes.insert(fid.clone(), frame);
        doc.nodes.insert(tid, title);
        doc.nodes.insert(iid, photo);
        doc.nodes.insert(rid, rect);
        if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
            p.children.push(fid);
        }
    }
    doc
}

#[test]
fn empty_document_is_rejected_for_every_format() {
    for f in [ExportFormat::Pdf, ExportFormat::Svg, ExportFormat::Png] {
        assert_eq!(
            export(&Document::new("d"), f, QualityPreset::Draft),
            Err(ExportError::EmptyDocument)
        );
    }
}

#[test]
fn png_stub_still_says_not_implemented() {
    assert_eq!(
        export(&doc_with_a_frame(), ExportFormat::Png, QualityPreset::Print),
        Err(ExportError::NotImplemented("png"))
    );
}

#[test]
fn presets_are_ordered_four_stops() {
    let d = ExportQuality::from_preset(QualityPreset::Draft);
    let s = ExportQuality::from_preset(QualityPreset::Standard);
    let h = ExportQuality::from_preset(QualityPreset::High);
    let p = ExportQuality::from_preset(QualityPreset::Print);
    assert!(d.dpi < s.dpi && s.dpi < h.dpi && h.dpi < p.dpi);
    assert!(
        d.jpeg_quality < s.jpeg_quality
            && s.jpeg_quality < h.jpeg_quality
            && h.jpeg_quality < p.jpeg_quality
    );
}

#[test]
fn pdf_export_reports_progress_with_job_id_and_writes_valid_file() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.pdf");
    let job = ExportJob::new(JobId::parse("job-1").unwrap(), CancelToken::new());
    let mut seen = Vec::new();
    let outcome = export_to_file(
        &doc_with_a_frame(),
        ExportFormat::Pdf,
        QualityPreset::Standard,
        &out,
        &job,
        &mut |p| seen.push(p),
    )
    .unwrap();
    assert!(out.exists());
    let bytes = std::fs::read(&out).unwrap();
    assert_eq!(outcome.bytes, bytes.len() as u64);
    assert!(bytes.starts_with(b"%PDF-1.4"));
    assert!(bytes.ends_with(b"%%EOF\n"));
    assert!(seen.iter().all(|p| p.job_id == job.id));
    assert_eq!(seen.first().unwrap().phase, ExportPhase::Load);
    assert!(seen.iter().any(|p| p.phase == ExportPhase::Page));
    assert_eq!(seen.last().unwrap().phase, ExportPhase::Finish);
}

#[test]
fn a_cancelled_job_stops_before_rendering() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.pdf");
    let job = ExportJob::detached();
    job.cancel.cancel();
    let result = export_to_file(
        &doc_with_a_frame(),
        ExportFormat::Pdf,
        QualityPreset::Draft,
        &out,
        &job,
        &mut |_| {},
    );
    assert_eq!(result, Err(ExportError::Cancelled));
    assert!(!out.exists());
}

#[test]
#[allow(clippy::cast_precision_loss)]
fn six_page_pdf_is_lightweight_deduplicated_and_ordered_by_quality() {
    let doc = six_page_photo_doc();
    let presets = [
        QualityPreset::Draft,
        QualityPreset::Standard,
        QualityPreset::High,
        QualityPreset::Print,
    ];
    let mut sizes = Vec::new();
    for preset in presets {
        let t0 = Instant::now();
        let bytes = export(&doc, ExportFormat::Pdf, preset).unwrap();
        let ms = t0.elapsed().as_millis();
        let text = String::from_utf8_lossy(&bytes);
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(text.contains("/Count 6"), "expected 6 pages");
        assert!(
            text.contains("/Subtype /Image"),
            "expected embedded image XObject"
        );
        // The shared hero image across all 6 pages must be embedded only ONCE.
        let im_count = text.matches("/Subtype /Image").count();
        assert_eq!(
            im_count, 1,
            "shared photo across 6 pages must be deduplicated to 1 XObject, got {im_count}"
        );
        println!(
            "PDF_BENCH preset={preset:?} bytes={} ({:.1} KB) ms={ms}",
            bytes.len(),
            bytes.len() as f64 / 1024.0
        );
        sizes.push(bytes.len());
    }
    // 6-page document must stay tiny (well under 500 KB — nowhere near 100 MB).
    assert!(
        sizes[1] < 500_000,
        "Standard 6-page PDF must be < 500 KB, got {} bytes",
        sizes[1]
    );
    assert!(
        sizes[0] <= sizes[1] && sizes[1] <= sizes[2] && sizes[2] <= sizes[3],
        "PDF sizes should grow monotonically across Draft -> Standard -> High -> Print: {sizes:?}"
    );
}

#[test]
fn svg_export_renders_vector_markup() {
    let doc = doc_with_a_frame();
    let bytes = export(&doc, ExportFormat::Svg, QualityPreset::Standard).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.starts_with("<svg "));
    assert!(text.ends_with("</svg>"));
    let fid = doc.frames()[0].id().clone();
    let single = svg::render_node(&doc, &fid).unwrap();
    assert!(single.contains("<rect "));
}
