use std::io::{Cursor, Read as _};
use std::time::Instant;

use archa_core::{CancelToken, Id, JobId};
use archa_export::{
    ExportError, ExportFormat, ExportJob, ExportOptions, ExportPhase, ExportQuality,
    ImageFormatMode, QualityPreset, export, export_to_file, export_with_options,
    export_with_report, svg,
};
use archa_models::{
    Cap, Color, ConnectorEnd, ConnectorNode, Document, Effect, EllipseNode, FillRule, FontStyle,
    GradientStop, ImageFit, ImageNode, LineCap, LineJoin, ListKind, Node, NodeBase, Paint,
    PathNode, Point, PolygonNode, RectNode, Routing, Shadow, Stroke, StrokeAlign, TextAlign,
    TextCase, TextEffect, TextEffectKind, TextNode, TextSizing, TextSpan, ViewBox, Visual,
};
use base64::Engine as _;
use flate2::read::ZlibDecoder;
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

fn color(l: f64, c: f64, h: f64, a: f64) -> Color {
    Color { l, c, h, a }
}

/// Decompresses all FlateDecode content streams in a PDF byte slice so tests can assert PDF operators.
fn decompress_pdf_streams(pdf: &[u8]) -> String {
    let mut out = String::new();
    let stream_marker = b"stream\n";
    let end_marker = b"\nendstream";
    let mut pos = 0;
    while let Some(rel) = pdf[pos..]
        .windows(stream_marker.len())
        .position(|w| w == stream_marker)
    {
        let start = pos + rel + stream_marker.len();
        let Some(end_rel) = pdf[start..]
            .windows(end_marker.len())
            .position(|w| w == end_marker)
        else {
            break;
        };
        let slice = &pdf[start..start + end_rel];
        let mut dec = ZlibDecoder::new(slice);
        let mut text = String::new();
        if dec.read_to_string(&mut text).is_ok() {
            out.push_str(&text);
            out.push('\n');
        } else if let Ok(raw) = std::str::from_utf8(slice) {
            out.push_str(raw);
            out.push('\n');
        }
        pos = start + end_rel + end_marker.len();
    }
    out
}

/// Returns raw PDF headers/body combined with all decompressed FlateDecode streams (including PDF 1.5 `/ObjStm`).
fn pdf_full_text(pdf: &[u8]) -> String {
    let mut out = String::from_utf8_lossy(pdf).into_owned();
    out.push('\n');
    out.push_str(&decompress_pdf_streams(pdf));
    out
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

fn make_noisy_jpeg_data_url(width: u32, height: u32, seed: u64) -> String {
    let mut state = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut img = RgbImage::new(width, height);
    for (x, y, px) in img.enumerate_pixels_mut() {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let n = i32::try_from((state >> 56) & 0x3f).unwrap_or(0) - 32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let r = ((i32::try_from((x * 255) / width.max(1)).unwrap_or(0) + n).clamp(0, 255)) as u8;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let g = ((i32::try_from((y * 255) / height.max(1)).unwrap_or(0) + n).clamp(0, 255)) as u8;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let b = ((i32::try_from(((x + y) * 127) / (width + height).max(1)).unwrap_or(0) + n)
            .clamp(0, 255)) as u8;
        *px = Rgb([r, g, b]);
    }
    let mut jpg_bytes = Vec::new();
    let mut cursor = Cursor::new(&mut jpg_bytes);
    img.write_to(&mut cursor, image::ImageFormat::Jpeg).unwrap();
    format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&jpg_bytes)
    )
}

fn make_six_page_doc(srcs: Vec<String>) -> Document {
    let mut doc = Document::new("6-Page Portfolio");
    let root = doc.pages[0].root_id.clone();
    for (i, src) in srcs.into_iter().enumerate() {
        let fid = Id::new();
        let mut frame = Node::frame(
            fid.clone(),
            format!("Page {}", i + 1),
            root.clone(),
            f64::from(u32::try_from(i).unwrap_or(0)) * 850.0,
            0.0,
            794.0,
            1123.0,
        );
        if let Node::Frame(ref mut f) = frame {
            f.visual.fills = white_fill();
        }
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
            src,
            fit: ImageFit::Crop,
            corner_radius: 12.0,
        });
        if let Node::Frame(ref mut f) = frame {
            f.children = vec![iid.clone()];
        }
        doc.nodes.insert(fid.clone(), frame);
        doc.nodes.insert(iid, photo);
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
    assert!(bytes.starts_with(b"%PDF-1.5"));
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
fn selection_node_ids_exports_only_requested_frames() {
    let mut doc = Document::new("Multi");
    let root = doc.pages[0].root_id.clone();
    let mut ids = Vec::new();
    for i in 0..3 {
        let fid = Id::new();
        doc.nodes.insert(
            fid.clone(),
            Node::frame(
                fid.clone(),
                format!("Frame {i}"),
                root.clone(),
                f64::from(i) * 500.0,
                0.0,
                400.0,
                300.0,
            ),
        );
        if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
            p.children.push(fid.clone());
        }
        ids.push(fid);
    }
    let only_two = vec![ids[0].clone(), ids[2].clone()];
    let bytes = export_with_options(
        &doc,
        ExportFormat::Pdf,
        QualityPreset::Standard,
        &ExportOptions {
            node_ids: Some(&only_two),
            ..ExportOptions::default()
        },
    )
    .unwrap();
    let text = pdf_full_text(&bytes);
    assert!(text.contains("/Count 2"), "expected only 2 selected pages");
}

#[test]
fn advanced_quality_override_lossless_and_grayscale_are_honored() {
    let src = make_noisy_jpeg_data_url(300, 200, 42);
    let doc = make_six_page_doc(vec![src]);

    let lossless = export_with_options(
        &doc,
        ExportFormat::Pdf,
        QualityPreset::Standard,
        &ExportOptions {
            quality: Some(ExportQuality {
                dpi: 150,
                downsample_above: 20,
                image_format: ImageFormatMode::Lossless,
                jpeg_quality: 80,
                effect_dpi: 150,
                strip_metadata: true,
                grayscale: true,
            }),
            ..ExportOptions::default()
        },
    )
    .unwrap();
    let text = String::from_utf8_lossy(&lossless);
    assert!(
        text.contains("/ColorSpace /DeviceGray"),
        "grayscale override must emit DeviceGray"
    );
    assert!(
        text.contains("/Subtype /Image") && text.contains("/Filter /FlateDecode"),
        "lossless override must emit FlateDecode image"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn pdf_renders_gradients_path_rotation_shadow_wrapping_fonts_and_group_opacity() {
    let mut doc = Document::new("Fidelity");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 600.0, 800.0);

    // Rect with linear gradient + drop shadow + rotation
    let r1 = Id::new();
    let mut r1b = NodeBase::new(r1.clone(), "GradRect");
    r1b.parent_id = Some(fid.clone());
    r1b.x = 40.0;
    r1b.y = 40.0;
    r1b.width = 200.0;
    r1b.height = 100.0;
    r1b.rotation = 15.0;
    let rect1 = Node::Rect(RectNode {
        base: r1b,
        visual: Visual {
            fills: vec![Paint::LinearGradient {
                stops: vec![
                    GradientStop {
                        position: 0.0,
                        color: color(0.7, 0.2, 20.0, 1.0),
                    },
                    GradientStop {
                        position: 0.5,
                        color: color(0.8, 0.15, 120.0, 1.0),
                    },
                    GradientStop {
                        position: 1.0,
                        color: color(0.5, 0.2, 250.0, 1.0),
                    },
                ],
                angle: 90.0,
                visible: true,
            }],
            strokes: Vec::new(),
            effects: vec![Effect::DropShadow(Shadow {
                x: 4.0,
                y: 8.0,
                blur: 16.0,
                color: color(0.0, 0.0, 0.0, 0.3),
                visible: true,
            })],
        },
        corner_radius: 12.0,
    });

    // Rect with radial gradient
    let r2 = Id::new();
    let mut r2b = NodeBase::new(r2.clone(), "RadRect");
    r2b.parent_id = Some(fid.clone());
    r2b.x = 280.0;
    r2b.y = 40.0;
    r2b.width = 120.0;
    r2b.height = 120.0;
    let rect2 = Node::Rect(RectNode {
        base: r2b,
        visual: Visual {
            fills: vec![Paint::RadialGradient {
                stops: vec![
                    GradientStop {
                        position: 0.0,
                        color: color(0.95, 0.1, 60.0, 1.0),
                    },
                    GradientStop {
                        position: 1.0,
                        color: color(0.4, 0.2, 280.0, 1.0),
                    },
                ],
                center: Point { x: 0.5, y: 0.5 },
                radius: Point { x: 0.5, y: 0.5 },
                visible: true,
            }],
            ..Visual::default()
        },
        corner_radius: 0.0,
    });

    // SVG Path with Bezier curve & evenodd rule
    let pid = Id::new();
    let mut pb = NodeBase::new(pid.clone(), "Wave");
    pb.parent_id = Some(fid.clone());
    pb.x = 40.0;
    pb.y = 200.0;
    pb.width = 200.0;
    pb.height = 80.0;
    let path_node = Node::Path(PathNode {
        base: pb,
        visual: Visual {
            fills: vec![Paint::Solid {
                color: color(0.6, 0.2, 180.0, 1.0),
                visible: true,
            }],
            ..Visual::default()
        },
        d: "M 0 40 C 30 0 70 80 100 40 Z".to_owned(),
        view_box: ViewBox {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 80.0,
        },
        fill_rule: FillRule::Evenodd,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
    });

    // Wrapped serif italic underlined text with letter spacing + uppercase
    let tid = Id::new();
    let mut tb = NodeBase::new(tid.clone(), "Body");
    tb.parent_id = Some(fid.clone());
    tb.x = 40.0;
    tb.y = 320.0;
    tb.width = 160.0;
    tb.height = 120.0;
    let text_node = Node::Text(TextNode {
        base: tb,
        // Text without a fill is invisible on the canvas, so it is not printed either.
        visual: Visual {
            fills: vec![Paint::Solid {
                color: color(0.2, 0.0, 0.0, 1.0),
                visible: true,
            }],
            ..Visual::default()
        },
        text: "This is a deliberately long sentence that must wrap across multiple lines in PDF"
            .to_owned(),
        font_family: "Georgia".to_owned(),
        font_size: 16.0,
        font_weight: 700,
        font_style: FontStyle::Italic,
        line_height: 1.3,
        letter_spacing: 1.5,
        text_align: TextAlign::Center,
        text_sizing: TextSizing::Fixed,
        underline: true,
        strikethrough: true,
        text_case: TextCase::Upper,
        list: ListKind::Bullet,
        spans: Vec::new(),
        text_effect: None,
        curve: 0.0,
    });

    // Connector with explicit elbow points and arrow cap
    let cid = Id::new();
    let mut cb = NodeBase::new(cid.clone(), "Link");
    cb.parent_id = Some(fid.clone());
    cb.x = 40.0;
    cb.y = 500.0;
    cb.width = 200.0;
    cb.height = 60.0;
    let conn = Node::Connector(ConnectorNode {
        base: cb,
        start: ConnectorEnd {
            node_id: None,
            side: archa_models::Side::Auto,
            x: 0.0,
            y: 0.0,
        },
        end: ConnectorEnd {
            node_id: None,
            side: archa_models::Side::Auto,
            x: 200.0,
            y: 60.0,
        },
        routing: Routing::Elbow,
        corner_radius: 8.0,
        start_cap: Cap::Dot,
        end_cap: Cap::Arrow,
        strokes: vec![archa_models::Stroke {
            color: color(0.2, 0.0, 0.0, 1.0),
            width: 2.0,
            align: archa_models::StrokeAlign::Center,
            visible: true,
        }],
        points: vec![
            Point { x: 0.0, y: 0.0 },
            Point { x: 100.0, y: 0.0 },
            Point { x: 100.0, y: 60.0 },
            Point { x: 200.0, y: 60.0 },
        ],
    });

    // Semi-transparent group container (must emit Form Transparency Group)
    let gid = Id::new();
    let mut gframe = Node::frame(
        gid.clone(),
        "FadeGroup",
        fid.clone(),
        300.0,
        300.0,
        120.0,
        120.0,
    );
    gframe.base_mut().opacity = 0.5;

    if let Node::Frame(ref mut f) = frame {
        f.children = vec![
            r1.clone(),
            r2.clone(),
            pid.clone(),
            tid.clone(),
            cid.clone(),
            gid.clone(),
        ];
    }
    doc.nodes.insert(fid.clone(), frame);
    doc.nodes.insert(r1, rect1);
    doc.nodes.insert(r2, rect2);
    doc.nodes.insert(pid, path_node);
    doc.nodes.insert(tid, text_node);
    doc.nodes.insert(cid, conn);
    doc.nodes.insert(gid, gframe);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid.clone());
    }

    let report = export_with_report(
        &doc,
        ExportFormat::Pdf,
        QualityPreset::Standard,
        &ExportOptions::default(),
    )
    .unwrap();
    let bytes = report.bytes;
    let raw = pdf_full_text(&bytes);
    let stream = decompress_pdf_streams(&bytes);

    assert!(
        raw.contains("/ShadingType 2"),
        "expected axial shading for linear gradient"
    );
    assert!(
        raw.contains("/ShadingType 3"),
        "expected radial shading for radial gradient"
    );
    assert!(
        raw.contains("/FunctionType 3"),
        "expected stitching function for 3-stop gradient"
    );
    assert!(
        raw.contains("/BaseFont /Times-BoldItalic")
            || (raw.contains("/Subtype /Type0") && raw.to_ascii_lowercase().contains("georgia")),
        "expected Georgia embedded as Type0 subset or mapped to Times-BoldItalic; warnings={:?}; fonts={:?}",
        report.warnings,
        raw.lines()
            .filter(|l| l.contains("/BaseFont"))
            .collect::<Vec<_>>()
    );
    assert!(
        raw.contains("/Subtype /Form") && raw.contains("/S /Transparency"),
        "expected transparency group form XObject"
    );
    assert!(stream.contains(" sh\n"), "expected shading draw operator");
    assert!(
        stream.contains("f*\n"),
        "expected evenodd fill rule for Path"
    );
    assert!(
        stream.contains(" c "),
        "expected cubic Bezier curve for Path"
    );
    assert!(stream.contains(" Tc "), "expected letter spacing operator");
    assert!(
        stream.matches("Tj").count() >= 3,
        "expected wrapped multi-line text"
    );

    // SVG parity assertions on the same document
    let svg_out = svg::render_node(&doc, &fid).unwrap();
    assert!(svg_out.contains("<linearGradient"));
    assert!(svg_out.contains("<radialGradient"));
    assert!(svg_out.contains("<filter"));
    assert!(svg_out.contains("rotate(15.00"));
    assert!(svg_out.contains("fill-rule=\"evenodd\""));
    assert!(svg_out.contains("font-style=\"italic\""));
}

#[test]
fn missing_asset_image_continues_with_placeholder_and_warning() {
    let mut doc = Document::new("MissingAsset");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 400.0, 300.0);
    let iid = Id::new();
    let mut ibase = NodeBase::new(iid.clone(), "Broken");
    ibase.parent_id = Some(fid.clone());
    ibase.width = 200.0;
    ibase.height = 150.0;
    let img = Node::Image(ImageNode {
        base: ibase,
        visual: Visual::default(),
        src: "asset:images/does-not-exist.png".to_owned(),
        fit: ImageFit::Crop,
        corner_radius: 0.0,
    });
    if let Node::Frame(ref mut f) = frame {
        f.children = vec![iid.clone()];
    }
    doc.nodes.insert(fid.clone(), frame);
    doc.nodes.insert(iid, img);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let report = export_with_report(
        &doc,
        ExportFormat::Pdf,
        QualityPreset::Standard,
        &ExportOptions::default(),
    )
    .unwrap();
    assert!(
        report.bytes.starts_with(b"%PDF-1.5") && report.bytes.ends_with(b"%%EOF\n"),
        "export must still produce a valid PDF"
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("skipped image") && w.contains("does-not-exist.png")),
        "expected explicit skipped-image warning, got {:?}",
        report.warnings
    );
    let stream = decompress_pdf_streams(&report.bytes);
    assert!(
        stream.contains("Missing image"),
        "expected visible placeholder marker for broken image"
    );
}

#[test]
fn corrupt_image_continues_and_preserves_valid_sibling_image() {
    let valid_png = {
        let img = RgbImage::from_fn(64, 64, |x, y| {
            #[allow(clippy::cast_possible_truncation)]
            Rgb([(x * 4) as u8, (y * 4) as u8, 128])
        });
        let mut buf = Vec::new();
        img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&buf)
        )
    };
    let corrupt_png = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(b"not-a-valid-png-payload")
    );

    let mut doc = Document::new("MixedImages");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 400.0, 300.0);

    let bad_id = Id::new();
    let mut bad_base = NodeBase::new(bad_id.clone(), "Corrupt");
    bad_base.parent_id = Some(fid.clone());
    bad_base.width = 120.0;
    bad_base.height = 80.0;
    let bad_img = Node::Image(ImageNode {
        base: bad_base,
        visual: Visual::default(),
        src: corrupt_png,
        fit: ImageFit::Fill,
        corner_radius: 0.0,
    });

    let good_id = Id::new();
    let mut good_base = NodeBase::new(good_id.clone(), "Good");
    good_base.parent_id = Some(fid.clone());
    good_base.x = 150.0;
    good_base.width = 120.0;
    good_base.height = 80.0;
    let good_img = Node::Image(ImageNode {
        base: good_base,
        visual: Visual::default(),
        src: valid_png,
        fit: ImageFit::Fill,
        corner_radius: 0.0,
    });

    if let Node::Frame(ref mut f) = frame {
        f.children = vec![bad_id.clone(), good_id.clone()];
    }
    doc.nodes.insert(fid.clone(), frame);
    doc.nodes.insert(bad_id, bad_img);
    doc.nodes.insert(good_id, good_img);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let report = export_with_report(
        &doc,
        ExportFormat::Pdf,
        QualityPreset::Standard,
        &ExportOptions::default(),
    )
    .unwrap();
    let raw = String::from_utf8_lossy(&report.bytes);
    assert_eq!(
        raw.matches("/Subtype /Image").count(),
        1,
        "valid sibling image must still be embedded"
    );
    assert!(
        report.warnings.iter().any(|w| w.contains("skipped image")),
        "expected warning for corrupt image, got {:?}",
        report.warnings
    );
    assert!(
        decompress_pdf_streams(&report.bytes).contains("Missing image"),
        "expected placeholder drawn for corrupt image"
    );
}

#[test]
fn unknown_font_falls_back_to_base14_with_explicit_warning() {
    let mut doc = Document::new("UnknownFont");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 400.0, 200.0);
    let tid = Id::new();
    let mut tb = NodeBase::new(tid.clone(), "Title");
    tb.parent_id = Some(fid.clone());
    tb.width = 300.0;
    tb.height = 60.0;
    let text = Node::Text(TextNode {
        base: tb,
        visual: Visual::default(),
        text: "Hello fallback".to_owned(),
        font_family: "TotallyNonExistentFontXYZ".to_owned(),
        font_size: 20.0,
        font_weight: 400,
        font_style: FontStyle::Normal,
        line_height: 1.2,
        letter_spacing: 0.0,
        text_align: TextAlign::Left,
        text_sizing: TextSizing::AutoWidth,
        underline: false,
        strikethrough: false,
        text_case: TextCase::None,
        list: ListKind::None,
        spans: Vec::new(),
        text_effect: None,
        curve: 0.0,
    });
    if let Node::Frame(ref mut f) = frame {
        f.children = vec![tid.clone()];
    }
    doc.nodes.insert(fid.clone(), frame);
    doc.nodes.insert(tid, text);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let report = export_with_report(
        &doc,
        ExportFormat::Pdf,
        QualityPreset::Standard,
        &ExportOptions::default(),
    )
    .unwrap();
    let raw = pdf_full_text(&report.bytes);
    assert!(
        raw.contains("/BaseFont /Helvetica"),
        "expected Base-14 Helvetica fallback"
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("font fallback") && w.contains("TotallyNonExistentFontXYZ")),
        "expected explicit font fallback warning, got {:?}",
        report.warnings
    );
}

#[test]
fn non_winansi_cjk_and_emoji_report_explicitly_or_embed_fallback_font() {
    let mut doc = Document::new("Unicode");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 400.0, 200.0);
    let tid = Id::new();
    let mut tb = NodeBase::new(tid.clone(), "CJK");
    tb.parent_id = Some(fid.clone());
    tb.width = 300.0;
    tb.height = 60.0;
    let text = Node::Text(TextNode {
        base: tb,
        visual: Visual::default(),
        text: "Hello 你好 😀".to_owned(),
        font_family: "TotallyNonExistentFontXYZ".to_owned(),
        font_size: 20.0,
        font_weight: 400,
        font_style: FontStyle::Normal,
        line_height: 1.2,
        letter_spacing: 0.0,
        text_align: TextAlign::Left,
        text_sizing: TextSizing::AutoWidth,
        underline: false,
        strikethrough: false,
        text_case: TextCase::None,
        list: ListKind::None,
        spans: Vec::new(),
        text_effect: None,
        curve: 0.0,
    });
    if let Node::Frame(ref mut f) = frame {
        f.children = vec![tid.clone()];
    }
    doc.nodes.insert(fid.clone(), frame);
    doc.nodes.insert(tid, text);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let report = export_with_report(
        &doc,
        ExportFormat::Pdf,
        QualityPreset::Standard,
        &ExportOptions::default(),
    )
    .unwrap();
    let raw = String::from_utf8_lossy(&report.bytes);
    let has_missing_warning = report.warnings.iter().any(|w| w.contains("missing glyphs"));
    let has_embedded = raw.contains("/Subtype /Type0");
    assert!(
        has_missing_warning || has_embedded,
        "CJK/emoji must either be rendered with an embedded fallback font or explicitly warned, warnings={:?}",
        report.warnings
    );
}

#[test]
#[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
fn embedded_custom_font_is_subsetted_with_tounicode_and_stays_compact() {
    // Load a real local TTF font via `font_resolver` (Windows Arial, ~1 MB full font).
    let font_path = [
        r"C:\Windows\Fonts\arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
    ]
    .into_iter()
    .map(std::path::PathBuf::from)
    .find(|p| p.exists());
    let Some(font_path) = font_path else {
        eprintln!("skipping embedded subset test: no system TTF font found");
        return;
    };
    let full_bytes = std::fs::read(&font_path).unwrap();
    let full_len = full_bytes.len();

    let mut doc = Document::new("SubsetFont");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 400.0, 200.0);
    let tid = Id::new();
    let mut tb = NodeBase::new(tid.clone(), "Brand");
    tb.parent_id = Some(fid.clone());
    tb.width = 300.0;
    tb.height = 60.0;
    let text = Node::Text(TextNode {
        base: tb,
        visual: Visual::default(),
        text: "ArchaDev".to_owned(),
        font_family: "MyCustomBrandFont".to_owned(),
        font_size: 24.0,
        font_weight: 400,
        font_style: FontStyle::Normal,
        line_height: 1.2,
        letter_spacing: 0.0,
        text_align: TextAlign::Left,
        text_sizing: TextSizing::AutoWidth,
        underline: false,
        strikethrough: false,
        text_case: TextCase::None,
        list: ListKind::None,
        spans: Vec::new(),
        text_effect: None,
        curve: 0.0,
    });
    if let Node::Frame(ref mut f) = frame {
        f.children = vec![tid.clone()];
    }
    doc.nodes.insert(fid.clone(), frame);
    doc.nodes.insert(tid, text);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let resolver = |family: &str, _w: u32, _s: FontStyle| -> Option<Vec<u8>> {
        if family == "MyCustomBrandFont" {
            Some(full_bytes.clone())
        } else {
            None
        }
    };
    let report = export_with_report(
        &doc,
        ExportFormat::Pdf,
        QualityPreset::Standard,
        &ExportOptions {
            font_resolver: Some(&resolver),
            ..ExportOptions::default()
        },
    )
    .unwrap();

    let raw = pdf_full_text(&report.bytes);
    assert!(
        raw.contains("/Subtype /Type0"),
        "expected Type0 composite font"
    );
    assert!(
        raw.contains("/Subtype /CIDFontType2"),
        "expected CIDFontType2 descendant"
    );
    assert!(
        raw.contains("/FontFile2"),
        "expected embedded FontFile2 stream"
    );
    assert!(
        raw.contains("/ToUnicode"),
        "expected ToUnicode CMap for copy/search"
    );
    assert!(
        !report.warnings.iter().any(|w| w.contains("font fallback")),
        "must not warn about Base-14 fallback when custom font was embedded: {:?}",
        report.warnings
    );
    assert!(
        report.bytes.len() < full_len / 4,
        "subsetted PDF ({} bytes) must be much smaller than full font ({} bytes)",
        report.bytes.len(),
        full_len
    );
    println!(
        "FONT_SUBSET_BENCH full_font_bytes={full_len} subset_pdf_bytes={} ratio={:.3}",
        report.bytes.len(),
        report.bytes.len() as f64 / full_len as f64
    );
}

/// Golden structural parity test for a deterministic minimal document.
/// Note: Electron 1.20.0 Chromium PDF fixtures are not checked into this repo,
/// so this test locks down exact PDF geometry, resource structure, and operators.
#[test]
fn golden_pdf_structure_parity() {
    let mut doc = Document::new("Golden");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "A4", root.clone(), 0.0, 0.0, 595.0, 842.0);
    if let Node::Frame(ref mut f) = frame {
        f.visual.fills = white_fill();
    }
    let tid = Id::new();
    let mut tb = NodeBase::new(tid.clone(), "Heading");
    tb.parent_id = Some(fid.clone());
    tb.x = 40.0;
    tb.y = 40.0;
    tb.width = 400.0;
    tb.height = 40.0;
    let text = Node::Text(TextNode {
        base: tb,
        visual: Visual {
            fills: vec![Paint::Solid {
                color: color(0.0, 0.0, 0.0, 1.0),
                visible: true,
            }],
            ..Visual::default()
        },
        text: "Golden Parity".to_owned(),
        font_family: "GoldenFallbackOnly".to_owned(),
        font_size: 16.0,
        font_weight: 400,
        font_style: FontStyle::Normal,
        line_height: 1.2,
        letter_spacing: 0.0,
        text_align: TextAlign::Left,
        text_sizing: TextSizing::AutoWidth,
        underline: false,
        strikethrough: false,
        text_case: TextCase::None,
        list: ListKind::None,
        spans: Vec::new(),
        text_effect: None,
        curve: 0.0,
    });
    if let Node::Frame(ref mut f) = frame {
        f.children = vec![tid.clone()];
    }
    doc.nodes.insert(fid.clone(), frame);
    doc.nodes.insert(tid, text);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let report = export_with_report(
        &doc,
        ExportFormat::Pdf,
        QualityPreset::Standard,
        &ExportOptions {
            quality: Some(ExportQuality {
                strip_metadata: true,
                ..ExportQuality::from_preset(QualityPreset::Standard)
            }),
            ..ExportOptions::default()
        },
    )
    .unwrap();

    let raw = pdf_full_text(&report.bytes);
    assert!(report.bytes.starts_with(b"%PDF-1.5\n"));
    assert!(report.bytes.ends_with(b"%%EOF\n"));
    assert!(raw.contains("/Count 1"));
    assert!(raw.contains("/MediaBox [0 0 446.25 631.50]"));
    assert!(!raw.contains("/Info "));
    assert!(raw.contains("/BaseFont /Helvetica"));
    // Only the 1 referenced Base-14 font should be emitted (not all 12).
    assert_eq!(raw.matches("/Subtype /Type1").count(), 1);
    let stream = decompress_pdf_streams(&report.bytes);
    assert!(
        stream.contains("/F1 12 Tf") || stream.contains("/F1 12.00 Tf"),
        "missing font operator in stream"
    );
    assert!(stream.contains("(Golden Parity) Tj"));
    assert_eq!(
        report.warnings.len(),
        1,
        "expected exactly 1 fallback warning: {:?}",
        report.warnings
    );
}

#[test]
fn asset_image_resolves_from_asset_dir_and_emits_images_progress() {
    let dir = tempfile::tempdir().unwrap();
    let img_dir = dir.path().join("images");
    std::fs::create_dir_all(&img_dir).unwrap();
    let img = RgbImage::from_fn(200, 100, |x, y| {
        #[allow(clippy::cast_possible_truncation)]
        Rgb([((x * 255) / 200) as u8, ((y * 255) / 100) as u8, 128])
    });
    img.save(img_dir.join("hero.png")).unwrap();

    let mut doc = Document::new("WithAsset");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 400.0, 300.0);
    let iid = Id::new();
    let mut ibase = NodeBase::new(iid.clone(), "Hero");
    ibase.parent_id = Some(fid.clone());
    ibase.width = 200.0;
    ibase.height = 150.0;
    let node_img = Node::Image(ImageNode {
        base: ibase,
        visual: Visual::default(),
        src: "asset:images/hero.png".to_owned(),
        fit: ImageFit::Fit,
        corner_radius: 8.0,
    });
    if let Node::Frame(ref mut f) = frame {
        f.children = vec![iid.clone()];
    }
    doc.nodes.insert(fid.clone(), frame);
    doc.nodes.insert(iid, node_img);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let out = dir.path().join("asset.pdf");
    let mut phases = Vec::new();
    let job = ExportJob::detached();
    archa_export::export_to_file_with_options(
        &doc,
        ExportFormat::Pdf,
        QualityPreset::Standard,
        &ExportOptions {
            asset_dir: Some(dir.path()),
            ..ExportOptions::default()
        },
        &out,
        &job,
        &mut |p| phases.push(p.phase),
    )
    .unwrap();
    assert!(phases.contains(&ExportPhase::Images));
    let bytes = std::fs::read(&out).unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("/Subtype /Image"));
}

#[test]
#[allow(clippy::cast_precision_loss)]
fn six_page_noisy_photo_benchmark_and_dedup() {
    let presets = [
        QualityPreset::Draft,
        QualityPreset::Standard,
        QualityPreset::High,
        QualityPreset::Print,
    ];

    // Scenario A: 1 noisy 3000x2000 photo reused 6 times (tests SHA-256 dedup + decoded cache)
    let shared_3k = make_noisy_jpeg_data_url(3000, 2000, 1);
    let reused_doc = make_six_page_doc(vec![shared_3k; 6]);
    for preset in presets {
        let t0 = Instant::now();
        let bytes = export(&reused_doc, ExportFormat::Pdf, preset).unwrap();
        let ms = t0.elapsed().as_millis();
        let text = String::from_utf8_lossy(&bytes);
        let im_count = text.matches("/Subtype /Image").count();
        assert_eq!(im_count, 1, "reused photo must deduplicate to 1 XObject");
        println!(
            "PDF_BENCH scenario=reused_3000x2000 preset={preset:?} bytes={} ({:.1} KB) ms={ms}",
            bytes.len(),
            bytes.len() as f64 / 1024.0
        );
    }

    // Scenario B: 6 UNIQUE noisy 1600x1000 photos
    let unique_1600: Vec<String> = (1..=6)
        .map(|s| make_noisy_jpeg_data_url(1600, 1000, 100 + s))
        .collect();
    let doc_1600 = make_six_page_doc(unique_1600);
    let mut sizes_1600 = Vec::new();
    for preset in presets {
        let t0 = Instant::now();
        let bytes = export(&doc_1600, ExportFormat::Pdf, preset).unwrap();
        let ms = t0.elapsed().as_millis();
        let text = String::from_utf8_lossy(&bytes);
        assert_eq!(text.matches("/Subtype /Image").count(), 6);
        println!(
            "PDF_BENCH scenario=unique6_1600x1000 preset={preset:?} bytes={} ({:.1} KB) ms={ms}",
            bytes.len(),
            bytes.len() as f64 / 1024.0
        );
        sizes_1600.push(bytes.len());
    }
    assert!(
        sizes_1600[0] <= sizes_1600[1]
            && sizes_1600[1] <= sizes_1600[2]
            && sizes_1600[2] <= sizes_1600[3],
        "expected monotonic size growth across presets: {sizes_1600:?}"
    );
}

#[test]
fn path_ellipse_polygon_hard_drop_shadows_render_as_vectors() {
    let mut doc = Document::new("HardShadows");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 500.0, 300.0);

    let hard_shadow = vec![Effect::DropShadow(Shadow {
        x: 3.0,
        y: 4.0,
        blur: 0.0,
        color: color(0.7, 0.14, 71.0, 0.4),
        visible: true,
    })];

    let pid = Id::new();
    let mut pbase = NodeBase::new(pid.clone(), "WordmarkPath");
    pbase.parent_id = Some(fid.clone());
    pbase.x = 20.0;
    pbase.y = 20.0;
    pbase.width = 100.0;
    pbase.height = 50.0;
    let path_node = Node::Path(PathNode {
        base: pbase,
        visual: Visual {
            fills: vec![Paint::Solid {
                color: color(1.0, 0.0, 0.0, 1.0),
                visible: true,
            }],
            effects: hard_shadow.clone(),
            ..Visual::default()
        },
        d: "M0 0 L100 0 L100 50 L0 50 Z".to_owned(),
        view_box: ViewBox {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 50.0,
        },
        fill_rule: FillRule::Nonzero,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
    });

    let eid = Id::new();
    let mut ebase = NodeBase::new(eid.clone(), "BadgeEllipse");
    ebase.parent_id = Some(fid.clone());
    ebase.x = 160.0;
    ebase.y = 20.0;
    ebase.width = 60.0;
    ebase.height = 60.0;
    let ellipse_node = Node::Ellipse(EllipseNode {
        base: ebase,
        visual: Visual {
            fills: vec![Paint::Solid {
                color: color(0.5, 0.15, 250.0, 1.0),
                visible: true,
            }],
            effects: hard_shadow.clone(),
            ..Visual::default()
        },
    });

    let poly_id = Id::new();
    let mut poly_base = NodeBase::new(poly_id.clone(), "StarPoly");
    poly_base.parent_id = Some(fid.clone());
    poly_base.x = 260.0;
    poly_base.y = 20.0;
    poly_base.width = 60.0;
    poly_base.height = 60.0;
    let poly_node = Node::Polygon(PolygonNode {
        base: poly_base,
        visual: Visual {
            fills: vec![Paint::Solid {
                color: color(0.85, 0.15, 95.0, 1.0),
                visible: true,
            }],
            effects: hard_shadow,
            ..Visual::default()
        },
        sides: 6,
    });

    if let Node::Frame(ref mut f) = frame {
        f.children = vec![pid.clone(), eid.clone(), poly_id.clone()];
    }
    doc.nodes.insert(fid.clone(), frame);
    doc.nodes.insert(pid, path_node);
    doc.nodes.insert(eid, ellipse_node);
    doc.nodes.insert(poly_id, poly_node);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let bytes = export(&doc, ExportFormat::Pdf, QualityPreset::Standard).unwrap();
    let raw = String::from_utf8_lossy(&bytes);
    assert!(
        !raw.contains("/Subtype /Image"),
        "hard (blur=0) shadows must stay pure vector with zero raster images"
    );
    let stream = decompress_pdf_streams(&bytes);
    // 3 px -> 2.25 pt, -4 px -> -3 pt
    assert!(
        stream.contains("1 0 0 1 2.25 -3 cm") || stream.contains("1 0 0 1 2.250 -3.000 cm"),
        "expected vector shadow translation for path/polygon nodes"
    );
    // Also verify SVG includes filter on path & polygon.
    let svg = String::from_utf8(export(&doc, ExportFormat::Svg, QualityPreset::Standard).unwrap())
        .unwrap();
    assert_eq!(svg.matches("<feDropShadow ").count(), 3);
}

#[test]
fn soft_blurred_drop_shadow_uses_compact_smask_and_scales_with_preset() {
    let mut doc = Document::new("SoftShadow");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 900.0, 600.0);

    let make_card = |id: Id, x: f64| {
        let mut base = NodeBase::new(id, "Card");
        base.parent_id = Some(fid.clone());
        base.x = x;
        base.y = 80.0;
        base.width = 300.0;
        base.height = 200.0;
        Node::Rect(RectNode {
            base,
            visual: Visual {
                fills: white_fill(),
                effects: vec![Effect::DropShadow(Shadow {
                    x: 0.0,
                    y: 20.0,
                    blur: 40.0,
                    color: color(0.2, 0.1, 268.0, 0.35),
                    visible: true,
                })],
                ..Visual::default()
            },
            corner_radius: 20.0,
        })
    };

    let c1 = Id::new();
    let c2 = Id::new();
    if let Node::Frame(ref mut f) = frame {
        f.children = vec![c1.clone(), c2.clone()];
    }
    doc.nodes.insert(fid.clone(), frame);
    doc.nodes.insert(c1.clone(), make_card(c1, 60.0));
    doc.nodes.insert(c2.clone(), make_card(c2, 460.0));
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let mut sizes = Vec::new();
    for preset in [
        QualityPreset::Draft,
        QualityPreset::Standard,
        QualityPreset::High,
        QualityPreset::Print,
    ] {
        let bytes = export(&doc, ExportFormat::Pdf, preset).unwrap();
        let raw = String::from_utf8_lossy(&bytes);
        assert!(
            raw.contains("/SMask "),
            "soft shadow must use /SMask alpha mask"
        );
        // Two identical cards share ONE deduplicated shadow image XObject (1 RGB + 1 SMask = 2 /Subtype /Image).
        assert_eq!(
            raw.matches("/Subtype /Image").count(),
            2,
            "identical soft shadows must deduplicate to 1 Image + 1 SMask"
        );
        sizes.push(bytes.len());
    }
    assert!(
        sizes[0] <= sizes[1] && sizes[1] <= sizes[2] && sizes[2] <= sizes[3],
        "soft shadow PDF sizes should scale with preset: {sizes:?}"
    );
    assert!(
        sizes[3] < 24_000,
        "soft shadow Print PDF should stay compact, got {} bytes",
        sizes[3]
    );
}

#[test]
fn stroke_align_inside_and_outside_emit_clip_and_double_width() {
    let mut doc = Document::new("StrokeAlign");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 500.0, 200.0);

    let make_rect = |id: Id, x: f64, align: StrokeAlign| {
        let mut base = NodeBase::new(id, "Box");
        base.parent_id = Some(fid.clone());
        base.x = x;
        base.y = 40.0;
        base.width = 100.0;
        base.height = 80.0;
        Node::Rect(RectNode {
            base,
            visual: Visual {
                fills: white_fill(),
                strokes: vec![Stroke {
                    color: color(0.0, 0.0, 0.0, 1.0),
                    width: 4.0,
                    align,
                    visible: true,
                }],
                ..Visual::default()
            },
            corner_radius: 8.0,
        })
    };

    let r_in = Id::new();
    let r_mid = Id::new();
    let r_out = Id::new();
    if let Node::Frame(ref mut f) = frame {
        f.children = vec![r_in.clone(), r_mid.clone(), r_out.clone()];
    }
    doc.nodes.insert(fid.clone(), frame);
    doc.nodes
        .insert(r_in.clone(), make_rect(r_in, 20.0, StrokeAlign::Inside));
    doc.nodes
        .insert(r_mid.clone(), make_rect(r_mid, 160.0, StrokeAlign::Center));
    doc.nodes
        .insert(r_out.clone(), make_rect(r_out, 300.0, StrokeAlign::Outside));
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let bytes = export(&doc, ExportFormat::Pdf, QualityPreset::Standard).unwrap();
    let stream = decompress_pdf_streams(&bytes);
    // 4 px = 3 pt; inside/outside stroke at 2x = 6 pt with clipping.
    assert!(
        stream.contains("W n\n0 0 0 RG\n6 w")
            || stream.contains("W n\n0.0000 0.0000 0.0000 RG\n6.000 w")
    );
    assert!(
        stream.contains("W* n\n0 0 0 RG\n6 w")
            || stream.contains("W* n\n0.0000 0.0000 0.0000 RG\n6.000 w")
    );
    assert!(stream.contains("\n3 w\n") || stream.contains("3.000 w"));
}

#[test]
fn text_vertical_baseline_and_span_colors_match_canvas_formula() {
    let mut doc = Document::new("TextBaseline");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 400.0, 200.0);

    let tid = Id::new();
    let mut tb = NodeBase::new(tid.clone(), "Headline");
    tb.parent_id = Some(fid.clone());
    tb.x = 0.0;
    tb.y = 40.0;
    tb.width = 300.0;
    tb.height = 100.0;
    let text = Node::Text(TextNode {
        base: tb,
        visual: Visual {
            fills: vec![Paint::Solid {
                color: color(1.0, 0.0, 0.0, 1.0),
                visible: true,
            }],
            ..Visual::default()
        },
        text: "First\nSecond".to_owned(),
        font_family: "GoldenFallbackOnly".to_owned(),
        font_size: 20.0,
        font_weight: 400,
        font_style: FontStyle::Normal,
        line_height: 1.5,
        letter_spacing: 0.0,
        text_align: TextAlign::Left,
        text_sizing: TextSizing::AutoWidth,
        underline: false,
        strikethrough: false,
        text_case: TextCase::None,
        list: ListKind::None,
        spans: vec![TextSpan {
            start: 6,
            end: 12,
            fills: Some(vec![Paint::Solid {
                color: color(0.6, 0.2, 260.0, 1.0),
                visible: true,
            }]),
            font_family: None,
            font_size: None,
            font_weight: None,
            font_style: None,
            letter_spacing: None,
            underline: None,
            strikethrough: None,
        }],
        text_effect: Some(TextEffect {
            kind: TextEffectKind::Drop,
            color: Some(color(0.0, 0.0, 0.0, 0.5)),
            offset: 50.0,
            direction: 90.0,
            blur: 0.0,
            transparency: 0.0,
            thickness: 50.0,
            intensity: 50.0,
            spread: 50.0,
            roundness: 50.0,
        }),
        curve: 0.0,
    });
    if let Node::Frame(ref mut f) = frame {
        f.children = vec![tid.clone()];
    }
    doc.nodes.insert(fid.clone(), frame);
    doc.nodes.insert(tid, text);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let bytes = export(&doc, ExportFormat::Pdf, QualityPreset::Standard).unwrap();
    let stream = decompress_pdf_streams(&bytes);
    // Page h = 200 px = 150 pt. Line 0: y=40, lh=30, fs=20, baseline_css = 40 + 15 + 7.3 = 62.3 px = 46.725 pt -> ly = 103.28 pt.
    assert!(
        stream.contains("103.28 Td"),
        "expected canvas-matched baseline Y=103.28, got stream:\n{stream}"
    );
    // Text drop effect draws the line twice (shadow + main) for each line.
    assert_eq!(stream.matches("(First) Tj").count(), 2);
    assert_eq!(stream.matches("(Second) Tj").count(), 2);
}

#[test]
fn bundled_app_fonts_embed_without_helvetica_fallback() {
    let mut doc = Document::new("BundledFonts");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 600.0, 300.0);
    let mut children = Vec::new();
    for (idx, (family, weight, text)) in [
        ("Inter", 800, "Sandpiper Catering Menu"),
        ("Outfit", 400, "Freshly roasted daily for events."),
        ("Geist Mono", 500, "ORDER-2026-042"),
    ]
    .into_iter()
    .enumerate()
    {
        let tid = Id::new();
        let mut tb = NodeBase::new(tid.clone(), family);
        tb.parent_id = Some(fid.clone());
        #[allow(clippy::cast_precision_loss)]
        {
            tb.y = 20.0 + idx as f64 * 60.0;
        }
        tb.width = 500.0;
        tb.height = 40.0;
        doc.nodes.insert(
            tid.clone(),
            Node::Text(TextNode {
                base: tb,
                visual: Visual::default(),
                text: text.to_owned(),
                font_family: family.to_owned(),
                font_size: 20.0,
                font_weight: weight,
                font_style: FontStyle::Normal,
                line_height: 1.2,
                letter_spacing: 0.0,
                text_align: TextAlign::Left,
                text_sizing: TextSizing::AutoWidth,
                underline: false,
                strikethrough: false,
                text_case: TextCase::None,
                list: ListKind::None,
                spans: Vec::new(),
                text_effect: None,
                curve: 0.0,
            }),
        );
        children.push(tid);
    }
    if let Node::Frame(ref mut f) = frame {
        f.children = children;
    }
    doc.nodes.insert(fid.clone(), frame);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let report = export_with_report(
        &doc,
        ExportFormat::Pdf,
        QualityPreset::Standard,
        &ExportOptions::default(),
    )
    .unwrap();
    let raw = pdf_full_text(&report.bytes);
    assert!(
        !report.warnings.iter().any(|w| w.contains("font fallback")),
        "bundled fonts must never fall back to Helvetica, warnings={:?}",
        report.warnings
    );
    assert!(
        !raw.contains("/BaseFont /Helvetica"),
        "expected no Helvetica BaseFont fallback"
    );
    assert_eq!(
        raw.matches("/Subtype /Type0").count(),
        3,
        "expected 3 subsetted Type0 fonts (Inter, Outfit, Geist Mono)"
    );
    assert!(raw.contains("/FontFile2"));
    assert!(raw.contains("/ToUnicode"));
    assert!(
        report.bytes.len() < 64 * 1024,
        "3 subsetted bundled fonts should stay compact, got {} B",
        report.bytes.len()
    );
}

#[test]
fn auto_image_format_prefers_jpeg_when_flate_bloats_limited_palette_texture() {
    // Smooth limited-palette waves (`r`/`g`/`b` each span only ~16 values, so quantized `>> 2`
    // distinct color ratio is << 0.25 and `is_photographic` is false), yet raw RGB FlateDecode
    // is dramatically larger than JPEG.
    let (w, h) = (800u32, 500u32);
    let mut img = RgbImage::new(w, h);
    for (x, y, px) in img.enumerate_pixels_mut() {
        let fx = f64::from(x) * 0.035;
        let fy = f64::from(y) * 0.035;
        let wave = f64::midpoint(fx.sin() * fy.cos(), (fx * 0.5 - fy * 0.7).sin());
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let d = (wave * 7.5 + 7.5).round().clamp(0.0, 15.0) as u8;
        let dx = i64::from(x) - i64::from(w) / 2;
        let dy = i64::from(y) - i64::from(h) / 2;
        let rgb = if dx * dx + dy * dy < 130 * 130 {
            [248, 224 + d / 2, 108]
        } else {
            [236 + d, 226 + d, 212 + d]
        };
        *px = Rgb(rgb);
    }
    let mut png_bytes = Vec::new();
    img.write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .unwrap();
    let src = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&png_bytes)
    );

    let mut doc = Document::new("AutoImageSize");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 600.0, 400.0);
    let iid = Id::new();
    let mut ib = NodeBase::new(iid.clone(), "Card");
    ib.parent_id = Some(fid.clone());
    ib.width = 600.0;
    ib.height = 400.0;
    doc.nodes.insert(
        iid.clone(),
        Node::Image(ImageNode {
            base: ib,
            visual: Visual::default(),
            src,
            fit: ImageFit::Crop,
            corner_radius: 0.0,
        }),
    );
    if let Node::Frame(ref mut f) = frame {
        f.children = vec![iid];
    }
    doc.nodes.insert(fid.clone(), frame);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let auto_pdf = export(&doc, ExportFormat::Pdf, QualityPreset::Standard).unwrap();
    let lossless_opts = ExportOptions {
        quality: Some(ExportQuality {
            image_format: ImageFormatMode::Lossless,
            ..ExportQuality::from_preset(QualityPreset::Standard)
        }),
        ..ExportOptions::default()
    };
    let lossless_pdf = export_with_options(
        &doc,
        ExportFormat::Pdf,
        QualityPreset::Standard,
        &lossless_opts,
    )
    .unwrap();
    let auto_raw = String::from_utf8_lossy(&auto_pdf);
    assert!(
        auto_raw.contains("/Filter /DCTDecode"),
        "Auto mode must choose DCTDecode when FlateDecode bloats"
    );
    assert!(
        auto_pdf.len() < lossless_pdf.len(),
        "Auto ({} B) should be smaller than Lossless ({} B)",
        auto_pdf.len(),
        lossless_pdf.len()
    );
}

#[test]
fn jpeg_encoder_uses_420_chroma_subsampling_baseline() {
    let src = make_noisy_jpeg_data_url(640, 480, 42);
    let mut doc = Document::new("Jpeg420");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 640.0, 480.0);
    let iid = Id::new();
    let mut ib = NodeBase::new(iid.clone(), "Photo");
    ib.parent_id = Some(fid.clone());
    ib.width = 640.0;
    ib.height = 480.0;
    doc.nodes.insert(
        iid.clone(),
        Node::Image(ImageNode {
            base: ib,
            visual: Visual::default(),
            src,
            fit: ImageFit::Fill,
            corner_radius: 0.0,
        }),
    );
    if let Node::Frame(ref mut f) = frame {
        f.children = vec![iid];
    }
    doc.nodes.insert(fid.clone(), frame);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let pdf = export(&doc, ExportFormat::Pdf, QualityPreset::Standard).unwrap();
    // Locate the DCTDecode stream and verify baseline SOF0 (FF C0) with Y sampling factor 0x22 (4:2:0).
    let marker = b"/Filter /DCTDecode";
    let start = pdf
        .windows(marker.len())
        .position(|w| w == marker)
        .expect("expected DCTDecode stream");
    let stream_tag = b"stream\n";
    let s_off = pdf[start..]
        .windows(stream_tag.len())
        .position(|w| w == stream_tag)
        .expect("expected stream start")
        + start
        + stream_tag.len();
    let e_tag = b"\nendstream";
    let e_off = pdf[s_off..]
        .windows(e_tag.len())
        .position(|w| w == e_tag)
        .expect("expected stream end")
        + s_off;
    let jpeg = &pdf[s_off..e_off];
    assert!(jpeg.starts_with(&[0xFF, 0xD8]), "expected JPEG SOI");

    // Walk JPEG segments to find SOF0 (0xC0).
    let mut i = 2usize;
    let mut found_sof0 = false;
    while i + 4 < jpeg.len() {
        assert_eq!(jpeg[i], 0xFF, "invalid JPEG marker at {i}");
        let m = jpeg[i + 1];
        if m == 0xDA {
            break; // SOS
        }
        assert_ne!(m, 0xC2, "expected baseline SOF0, not progressive SOF2");
        let len = usize::from(u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]));
        if m == 0xC0 {
            let comps = jpeg[i + 9];
            assert_eq!(comps, 3, "expected 3 components (YCbCr)");
            let luma_sampling = jpeg[i + 11];
            let blue_diff_sampling = jpeg[i + 14];
            let red_diff_sampling = jpeg[i + 17];
            assert_eq!(luma_sampling, 0x22, "expected Y sampling 2x2 (4:2:0)");
            assert_eq!(blue_diff_sampling, 0x11, "expected Cb sampling 1x1");
            assert_eq!(red_diff_sampling, 0x11, "expected Cr sampling 1x1");
            found_sof0 = true;
            break;
        }
        i += 2 + len;
    }
    assert!(found_sof0, "missing SOF0 marker in embedded JPEG");
}

#[test]
fn pdf_size_limits_per_preset_and_strict_ordering() {
    // Realistic page with bundled Inter font + noisy 1200x800 photo + soft drop shadow.
    let src = make_noisy_jpeg_data_url(1200, 800, 99);
    let mut doc = Document::new("SizeLimits");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 800.0, 600.0);

    let iid = Id::new();
    let mut ib = NodeBase::new(iid.clone(), "Hero");
    ib.parent_id = Some(fid.clone());
    ib.x = 100.0;
    ib.y = 80.0;
    ib.width = 600.0;
    ib.height = 360.0;
    let mut iv = Visual::default();
    iv.effects.push(Effect::DropShadow(Shadow {
        x: 0.0,
        y: 16.0,
        blur: 32.0,
        color: color(0.2, 0.05, 260.0, 0.35),
        visible: true,
    }));
    doc.nodes.insert(
        iid.clone(),
        Node::Image(ImageNode {
            base: ib,
            visual: iv,
            src,
            fit: ImageFit::Crop,
            corner_radius: 16.0,
        }),
    );

    let tid = Id::new();
    let mut tb = NodeBase::new(tid.clone(), "Title");
    tb.parent_id = Some(fid.clone());
    tb.x = 100.0;
    tb.y = 480.0;
    tb.width = 600.0;
    tb.height = 48.0;
    let mut tv = Visual::default();
    tv.fills.push(Paint::Solid {
        color: color(0.15, 0.02, 250.0, 1.0),
        visible: true,
    });
    doc.nodes.insert(
        tid.clone(),
        Node::Text(TextNode {
            base: tb,
            visual: tv,
            text: "Sandpiper Preset Size Benchmark".to_owned(),
            font_family: "Inter".to_owned(),
            font_size: 28.0,
            font_weight: 700,
            font_style: FontStyle::Normal,
            line_height: 1.2,
            letter_spacing: 0.0,
            text_align: TextAlign::Left,
            text_sizing: TextSizing::Fixed,
            underline: false,
            strikethrough: false,
            text_case: TextCase::None,
            list: ListKind::None,
            spans: Vec::new(),
            text_effect: None,
            curve: 0.0,
        }),
    );

    if let Node::Frame(ref mut f) = frame {
        f.children = vec![iid, tid];
    }
    doc.nodes.insert(fid.clone(), frame);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let draft = export(&doc, ExportFormat::Pdf, QualityPreset::Draft).unwrap();
    let standard = export(&doc, ExportFormat::Pdf, QualityPreset::Standard).unwrap();
    let high = export(&doc, ExportFormat::Pdf, QualityPreset::High).unwrap();
    let print = export(&doc, ExportFormat::Pdf, QualityPreset::Print).unwrap();

    assert!(
        draft.len() <= 50 * 1024,
        "Draft must be <= 50 KB, got {} B",
        draft.len()
    );
    assert!(
        standard.len() <= 150 * 1024,
        "Standard must be <= 150 KB, got {} B",
        standard.len()
    );
    assert!(
        draft.len() < standard.len() && standard.len() < high.len() && high.len() < print.len(),
        "expected strictly increasing sizes: draft={} std={} high={} print={}",
        draft.len(),
        standard.len(),
        high.len(),
        print.len()
    );
}

#[test]
fn same_crop_thumbnail_reuses_existing_image_xobject() {
    let src = make_noisy_jpeg_data_url(800, 600, 7);
    let mut doc = Document::new("ThumbReuse");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 800.0, 600.0);

    let big_id = Id::new();
    let mut bb = NodeBase::new(big_id.clone(), "Large");
    bb.parent_id = Some(fid.clone());
    bb.width = 400.0;
    bb.height = 300.0;
    doc.nodes.insert(
        big_id.clone(),
        Node::Image(ImageNode {
            base: bb,
            visual: Visual::default(),
            src: src.clone(),
            fit: ImageFit::Fill,
            corner_radius: 0.0,
        }),
    );

    let small_id = Id::new();
    let mut sb = NodeBase::new(small_id.clone(), "Small");
    sb.parent_id = Some(fid.clone());
    sb.x = 420.0;
    sb.width = 120.0;
    sb.height = 90.0;
    doc.nodes.insert(
        small_id.clone(),
        Node::Image(ImageNode {
            base: sb,
            visual: Visual::default(),
            src,
            fit: ImageFit::Fill,
            corner_radius: 0.0,
        }),
    );

    if let Node::Frame(ref mut f) = frame {
        f.children = vec![big_id, small_id];
    }
    doc.nodes.insert(fid.clone(), frame);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    let pdf = export(&doc, ExportFormat::Pdf, QualityPreset::Standard).unwrap();
    let raw = String::from_utf8_lossy(&pdf);
    assert_eq!(
        raw.matches("/Subtype /Image").count(),
        1,
        "smaller Fill thumbnail must reuse larger XObject of the exact same crop"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn vector_multipage_size_limits_and_preset_separation() {
    let mut doc = Document::new("VectorMultiPage");
    let root = doc.pages[0].root_id.clone();

    for page_idx in 0..10u32 {
        let fid = Id::new();
        let mut frame = Node::frame(
            fid.clone(),
            format!("Page {}", page_idx + 1),
            root.clone(),
            f64::from(page_idx) * 1500.0,
            0.0,
            1200.0,
            900.0,
        );
        let mut children = Vec::new();
        for card_idx in 0..4u32 {
            let cid = Id::new();
            let mut cb = NodeBase::new(cid.clone(), format!("Card-{card_idx}"));
            cb.parent_id = Some(fid.clone());
            cb.x = 60.0 + f64::from(card_idx) * 270.0;
            cb.y = 80.0 + f64::from(page_idx % 3) * 120.0;
            cb.width = 240.0 + f64::from(page_idx * 8);
            cb.height = 180.0 + f64::from(card_idx * 10);
            let mut cv = Visual::default();
            cv.fills.push(Paint::Solid {
                color: color(0.95, 0.02, 240.0, 1.0),
                visible: true,
            });
            cv.effects.push(Effect::DropShadow(Shadow {
                x: 0.0,
                y: 12.0,
                blur: 24.0 + f64::from(page_idx * 2),
                color: color(0.2, 0.06, 260.0, 0.3),
                visible: true,
            }));
            doc.nodes.insert(
                cid.clone(),
                Node::Rect(RectNode {
                    base: cb,
                    visual: cv,
                    corner_radius: 16.0,
                }),
            );
            children.push(cid);
        }
        let tid = Id::new();
        let mut tb = NodeBase::new(tid.clone(), "Heading");
        tb.parent_id = Some(fid.clone());
        tb.x = 60.0;
        tb.y = 40.0;
        tb.width = 800.0;
        tb.height = 40.0;
        let mut tv = Visual::default();
        tv.fills.push(Paint::Solid {
            color: color(0.15, 0.02, 250.0, 1.0),
            visible: true,
        });
        doc.nodes.insert(
            tid.clone(),
            Node::Text(TextNode {
                base: tb,
                visual: tv,
                text: format!("Vector Section {}", page_idx + 1),
                font_family: "Inter".to_owned(),
                font_size: 24.0,
                font_weight: 700,
                font_style: FontStyle::Normal,
                line_height: 1.2,
                letter_spacing: 0.0,
                text_align: TextAlign::Left,
                text_sizing: TextSizing::Fixed,
                underline: false,
                strikethrough: false,
                text_case: TextCase::None,
                list: ListKind::None,
                spans: Vec::new(),
                text_effect: None,
                curve: 0.0,
            }),
        );
        children.push(tid);
        if let Node::Frame(ref mut f) = frame {
            f.children = children;
        }
        doc.nodes.insert(fid.clone(), frame);
        if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
            p.children.push(fid);
        }
    }

    let draft = export(&doc, ExportFormat::Pdf, QualityPreset::Draft).unwrap();
    let standard = export(&doc, ExportFormat::Pdf, QualityPreset::Standard).unwrap();
    let high = export(&doc, ExportFormat::Pdf, QualityPreset::High).unwrap();
    let print = export(&doc, ExportFormat::Pdf, QualityPreset::Print).unwrap();

    assert!(
        draft.len() <= 50 * 1024,
        "10-page vector Draft must be <= 50 KB, got {} B",
        draft.len()
    );
    assert!(
        standard.len() <= 150 * 1024,
        "10-page vector Standard must be <= 150 KB, got {} B",
        standard.len()
    );
    assert!(
        draft.len() < standard.len() && standard.len() < high.len() && high.len() < print.len(),
        "expected strict preset separation: draft={} std={} high={} print={}",
        draft.len(),
        standard.len(),
        high.len(),
        print.len()
    );
}

#[test]
fn jpeg_encoder_handles_alpha_grayscale_and_1px_image() {
    use image::{Rgba, RgbaImage};

    // 1. Alpha RGBA noisy photo -> DCTDecode + SMask
    let mut rgba = RgbaImage::new(200, 150);
    let mut state = 0xCAFE_BABE_1234_5678u64;
    for (x, y, px) in rgba.enumerate_pixels_mut() {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        let r = ((state >> 33) & 0xFF) as u8;
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        let g = ((state >> 33) & 0xFF) as u8;
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        let b = ((state >> 33) & 0xFF) as u8;
        let a = if x < 100 && y < 75 { 128 } else { 255 };
        *px = Rgba([r, g, b, a]);
    }
    let mut alpha_png = Vec::new();
    rgba.write_to(&mut Cursor::new(&mut alpha_png), image::ImageFormat::Png)
        .unwrap();
    let alpha_src = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&alpha_png)
    );

    // 2. 1x1 pixel RGB image
    let tiny = RgbImage::from_pixel(1, 1, Rgb([42, 128, 210]));
    let mut tiny_png = Vec::new();
    tiny.write_to(&mut Cursor::new(&mut tiny_png), image::ImageFormat::Png)
        .unwrap();
    let tiny_src = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&tiny_png)
    );

    let mut doc = Document::new("JpegEdgeCases");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    let mut frame = Node::frame(fid.clone(), "Page", root.clone(), 0.0, 0.0, 400.0, 300.0);

    let a_id = Id::new();
    let mut ab = NodeBase::new(a_id.clone(), "AlphaPhoto");
    ab.parent_id = Some(fid.clone());
    ab.width = 200.0;
    ab.height = 150.0;
    doc.nodes.insert(
        a_id.clone(),
        Node::Image(ImageNode {
            base: ab,
            visual: Visual::default(),
            src: alpha_src,
            fit: ImageFit::Fill,
            corner_radius: 0.0,
        }),
    );

    let t_id = Id::new();
    let mut tb = NodeBase::new(t_id.clone(), "Tiny1px");
    tb.parent_id = Some(fid.clone());
    tb.x = 220.0;
    tb.width = 50.0;
    tb.height = 50.0;
    doc.nodes.insert(
        t_id.clone(),
        Node::Image(ImageNode {
            base: tb,
            visual: Visual::default(),
            src: tiny_src,
            fit: ImageFit::Fill,
            corner_radius: 0.0,
        }),
    );

    if let Node::Frame(ref mut f) = frame {
        f.children = vec![a_id, t_id];
    }
    doc.nodes.insert(fid.clone(), frame);
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }

    // Force JPEG + Grayscale to exercise Luma JPEG + SMask + 1x1 JPEG path.
    let opts = ExportOptions {
        quality: Some(ExportQuality {
            image_format: ImageFormatMode::Jpeg,
            grayscale: true,
            ..ExportQuality::from_preset(QualityPreset::Standard)
        }),
        ..ExportOptions::default()
    };
    let pdf = export_with_options(&doc, ExportFormat::Pdf, QualityPreset::Standard, &opts).unwrap();
    let raw = pdf_full_text(&pdf);
    assert!(raw.contains("/Filter /DCTDecode"));
    assert!(raw.contains("/ColorSpace /DeviceGray"));
    assert!(raw.contains("/SMask "));
    assert!(raw.contains("/Width 1 /Height 1"));
}
