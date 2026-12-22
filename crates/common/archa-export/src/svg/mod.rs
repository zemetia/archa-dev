//! Vector SVG renderer for documents and individual nodes.
//! Mirrors Electron 1.20.0's `packages/formats/src/svg.ts` (gradients, clipPath, filters, rotation,
//! preserveAspectRatio, path attributes, and connector points).

use std::fmt::Write as _;

use archa_core::Id;
use archa_models::{
    Document, Effect, FillRule, FontStyle, ImageFit, LineCap, LineJoin, Node, Paint, PaintFit,
    Stroke, TextAlign,
};

use crate::color::{oklch_to_rgba, rgba_to_hex};
use crate::pdf::text::display_lines;
use crate::{ExportError, Result};

/// Renders the first visible top-level frame of `doc` as standalone SVG bytes.
pub fn render(doc: &Document) -> Result<Vec<u8>> {
    let frames = doc.frames();
    let frame = frames
        .into_iter()
        .find(|f| f.base().visible)
        .ok_or(ExportError::EmptyDocument)?;
    Ok(render_node(doc, frame.id())?.into_bytes())
}

/// Renders a single node and its subtree as SVG markup (used by the `export_svg` MCP tool).
pub fn render_node(doc: &Document, node_id: &Id) -> Result<String> {
    let node = doc
        .node(node_id)
        .ok_or_else(|| ExportError::NodeNotFound(node_id.to_string()))?;
    let b = node.base();
    let w = b.width.max(1.0);
    let h = b.height.max(1.0);
    let mut defs = Vec::<String>::new();
    let mut body = String::with_capacity(1024);
    write_node(doc, node_id, true, &mut defs, &mut body);

    let overflow = if matches!(node, Node::Connector(_)) {
        r#" overflow="visible""#
    } else {
        ""
    };
    let mut out = String::with_capacity(body.len() + 256);
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w:.2}" height="{h:.2}" viewBox="0 0 {w:.2} {h:.2}"{overflow}>"#
    );
    if !defs.is_empty() {
        out.push_str("<defs>");
        for d in defs {
            out.push_str(&d);
        }
        out.push_str("</defs>");
    }
    out.push_str(&body);
    out.push_str("</svg>");
    Ok(out)
}

#[allow(clippy::too_many_lines, clippy::many_single_char_names)]
fn write_node(doc: &Document, id: &Id, is_root: bool, defs: &mut Vec<String>, out: &mut String) {
    let Some(node) = doc.node(id) else {
        return;
    };
    let b = node.base();
    if !b.visible || matches!(node, Node::Page(_)) {
        return;
    }
    let tx = if is_root { 0.0 } else { b.x };
    let ty = if is_root { 0.0 } else { b.y };
    let w = b.width;
    let h = b.height;

    let mut inner = String::new();
    let opacity = if b.opacity < 0.999 {
        format!(r#" opacity="{:.3}""#, b.opacity.clamp(0.0, 1.0))
    } else {
        String::new()
    };

    match node {
        Node::Frame(f) => {
            let paint = style_attrs(&f.visual.fills, &f.visual.strokes, id, defs, w, h, 0.0, 0.0);
            let filter = filter_attr(&f.visual.effects, id, defs);
            let clip = if f.clip {
                let cid = format!("c-{id}");
                defs.push(format!(
                    r#"<clipPath id="{cid}"><rect width="{w:.2}" height="{h:.2}" rx="{:.2}"/></clipPath>"#,
                    f.corner_radius.max(0.0)
                ));
                format!(r#" clip-path="url(#{cid})""#)
            } else {
                String::new()
            };
            let _ = write!(
                inner,
                r#"<g transform="translate({tx:.2} {ty:.2})"{opacity}{filter}><rect width="{w:.2}" height="{h:.2}" rx="{:.2}"{paint}/><g{clip}>"#,
                f.corner_radius.max(0.0)
            );
            for child in &f.children {
                write_node(doc, child, false, defs, &mut inner);
            }
            inner.push_str("</g></g>");
        }
        Node::Group(g) => {
            let _ = write!(
                inner,
                r#"<g transform="translate({tx:.2} {ty:.2})"{opacity}>"#
            );
            for child in &g.children {
                write_node(doc, child, false, defs, &mut inner);
            }
            inner.push_str("</g>");
        }
        Node::Page(_) => return,
        Node::Rect(r) => {
            let paint = style_attrs(&r.visual.fills, &r.visual.strokes, id, defs, w, h, tx, ty);
            let filter = filter_attr(&r.visual.effects, id, defs);
            let rx = if r.corner_radius > 0.0 {
                format!(r#" rx="{:.2}""#, r.corner_radius)
            } else {
                String::new()
            };
            let _ = write!(
                inner,
                r#"<rect x="{tx:.2}" y="{ty:.2}" width="{w:.2}" height="{h:.2}"{rx}{paint}{opacity}{filter}/>"#
            );
        }
        Node::Ellipse(e) => {
            let paint = style_attrs(&e.visual.fills, &e.visual.strokes, id, defs, w, h, tx, ty);
            let filter = filter_attr(&e.visual.effects, id, defs);
            let cx = tx + w * 0.5;
            let cy = ty + h * 0.5;
            let rx = w * 0.5;
            let ry = h * 0.5;
            let _ = write!(
                inner,
                r#"<ellipse cx="{cx:.2}" cy="{cy:.2}" rx="{rx:.2}" ry="{ry:.2}"{paint}{opacity}{filter}/>"#
            );
        }
        Node::Text(t) => {
            let fill = paint_attr(
                t.visual.fills.iter().rev().find(|p| is_visible_paint(p)),
                &format!("p-{id}"),
                defs,
                w,
                h,
                tx,
                ty,
            );
            let anchor = match t.text_align {
                TextAlign::Center => "middle",
                TextAlign::Right => "end",
                TextAlign::Left => "start",
            };
            let ax = match t.text_align {
                TextAlign::Center => tx + w * 0.5,
                TextAlign::Right => tx + w,
                TextAlign::Left => tx,
            };
            let style = if t.font_style == FontStyle::Italic {
                r#" font-style="italic""#
            } else {
                ""
            };
            let deco = match (t.underline, t.strikethrough) {
                (true, true) => r#" text-decoration="underline line-through""#,
                (true, false) => r#" text-decoration="underline""#,
                (false, true) => r#" text-decoration="line-through""#,
                (false, false) => "",
            };
            let ls = if t.letter_spacing.abs() > 0.001 {
                format!(r#" letter-spacing="{:.2}""#, t.letter_spacing)
            } else {
                String::new()
            };
            let lines = display_lines(&t.text, t.text_case, t.list);
            let line_h = t.font_size * t.line_height.max(1.0);
            let filter = filter_attr(&t.visual.effects, id, defs);
            for (i, line) in lines.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)]
                let ly = ty + t.font_size + (i as f64 * line_h);
                let escaped = xml_escape(line);
                let _ = write!(
                    inner,
                    r#"<text x="{ax:.2}" y="{ly:.2}" font-family="{}" font-size="{:.2}" font-weight="{}" text-anchor="{anchor}" fill="{fill}"{style}{deco}{ls}{opacity}{filter}>{escaped}</text>"#,
                    xml_escape(&t.font_family),
                    t.font_size,
                    t.font_weight
                );
            }
        }
        Node::Image(im) => {
            let ratio = match im.fit {
                ImageFit::Fill => "none",
                ImageFit::Fit => "xMidYMid meet",
                ImageFit::Crop => "xMidYMid slice",
            };
            let filter = filter_attr(&im.visual.effects, id, defs);
            let clip = if im.corner_radius > 0.0 {
                let cid = format!("c-{id}");
                defs.push(format!(
                    r#"<clipPath id="{cid}"><rect x="{tx:.2}" y="{ty:.2}" width="{w:.2}" height="{h:.2}" rx="{:.2}"/></clipPath>"#,
                    im.corner_radius
                ));
                format!(r#" clip-path="url(#{cid})""#)
            } else {
                String::new()
            };
            let _ = write!(
                inner,
                r#"<image href="{}" x="{tx:.2}" y="{ty:.2}" width="{w:.2}" height="{h:.2}" preserveAspectRatio="{ratio}"{clip}{opacity}{filter}/>"#,
                xml_escape(&im.src)
            );
        }
        Node::Path(p) => {
            let filter = filter_attr(&p.visual.effects, id, defs);
            let paint = style_attrs(&p.visual.fills, &p.visual.strokes, id, defs, w, h, 0.0, 0.0);
            let fill_rule = match p.fill_rule {
                FillRule::Nonzero => "",
                FillRule::Evenodd => r#" fill-rule="evenodd""#,
            };
            let cap = match p.line_cap {
                LineCap::Butt => "butt",
                LineCap::Round => "round",
                LineCap::Square => "square",
            };
            let join = match p.line_join {
                LineJoin::Miter => "miter",
                LineJoin::Round => "round",
                LineJoin::Bevel => "bevel",
            };
            let vb = p.view_box;
            let sx = if vb.width.abs() > 1e-6 {
                w / vb.width
            } else {
                1.0
            };
            let sy = if vb.height.abs() > 1e-6 {
                h / vb.height
            } else {
                1.0
            };
            let _ = write!(
                inner,
                r#"<path d="{}" transform="translate({tx:.2},{ty:.2}) scale({sx:.4},{sy:.4}) translate({:.2},{:.2})"{paint}{fill_rule} stroke-linecap="{cap}" stroke-linejoin="{join}"{opacity}{filter}/>"#,
                xml_escape(&p.d),
                -vb.x,
                -vb.y
            );
        }
        Node::Sticky(s) => {
            let filter = filter_attr(&s.visual.effects, id, defs);
            let paint = style_attrs(&s.visual.fills, &s.visual.strokes, id, defs, w, h, tx, ty);
            let _ = write!(
                inner,
                r#"<rect x="{tx:.2}" y="{ty:.2}" width="{w:.2}" height="{h:.2}" rx="8"{paint}{opacity}{filter}/>"#
            );
            if !s.text.is_empty() {
                let _ = write!(
                    inner,
                    r##"<text x="{:.2}" y="{:.2}" font-family="Inter, sans-serif" font-size="{:.2}" fill="#1a1a1a"{opacity}>{}</text>"##,
                    tx + 12.0,
                    ty + 12.0 + s.font_size,
                    s.font_size,
                    xml_escape(&s.text)
                );
            }
        }
        Node::Polygon(p) => {
            let filter = filter_attr(&p.visual.effects, id, defs);
            let paint = style_attrs(&p.visual.fills, &p.visual.strokes, id, defs, w, h, tx, ty);
            let cx = tx + w * 0.5;
            let cy = ty + h * 0.5;
            let rx = w * 0.5;
            let ry = h * 0.5;
            let sides = p.sides.max(3);
            let pts: Vec<String> = (0..sides)
                .map(|i| {
                    let a = -std::f64::consts::FRAC_PI_2
                        + (2.0 * std::f64::consts::PI * f64::from(i)) / f64::from(sides);
                    format!("{:.2},{:.2}", cx + rx * a.cos(), cy + ry * a.sin())
                })
                .collect();
            let _ = write!(
                inner,
                r#"<polygon points="{}"{paint}{opacity}{filter}/>"#,
                pts.join(" ")
            );
        }
        Node::Embed(_) => {
            let _ = write!(
                inner,
                r##"<rect x="{tx:.2}" y="{ty:.2}" width="{w:.2}" height="{h:.2}" fill="none" stroke="#cccccc"{opacity}/>"##
            );
        }
        Node::Connector(c) => {
            let stroke = stroke_attr(&c.strokes);
            if c.points.len() >= 2 {
                let d = c
                    .points
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let cmd = if i == 0 { "M" } else { "L" };
                        format!("{cmd}{:.2} {:.2}", tx + p.x, ty + p.y)
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                let _ = write!(inner, r#"<path d="{d}" fill="none"{stroke}{opacity}/>"#);
            } else {
                let _ = write!(
                    inner,
                    r#"<line x1="{tx:.2}" y1="{ty:.2}" x2="{:.2}" y2="{:.2}"{stroke}{opacity}/>"#,
                    tx + w,
                    ty + h
                );
            }
        }
    }

    if !is_root && b.rotation.abs() > 0.01 && !matches!(node, Node::Connector(_)) {
        let cx = b.x + w * 0.5;
        let cy = b.y + h * 0.5;
        let _ = write!(
            out,
            r#"<g transform="rotate({:.2} {cx:.2} {cy:.2})">{inner}</g>"#,
            b.rotation
        );
    } else {
        out.push_str(&inner);
    }
}

fn is_visible_paint(p: &Paint) -> bool {
    matches!(
        p,
        Paint::Solid { visible: true, .. }
            | Paint::LinearGradient { visible: true, .. }
            | Paint::RadialGradient { visible: true, .. }
            | Paint::Image { visible: true, .. }
    )
}

#[allow(clippy::too_many_arguments)]
fn paint_attr(
    paint: Option<&Paint>,
    id: &str,
    defs: &mut Vec<String>,
    w: f64,
    h: f64,
    ox: f64,
    oy: f64,
) -> String {
    let Some(p) = paint else {
        return "none".to_owned();
    };
    match p {
        Paint::Solid { color, .. } => {
            let rgba = oklch_to_rgba(*color);
            if rgba[3] < 0.999 {
                format!(
                    "rgba({},{},{},{:.3})",
                    (rgba[0] * 255.0).round(),
                    (rgba[1] * 255.0).round(),
                    (rgba[2] * 255.0).round(),
                    rgba[3]
                )
            } else {
                rgba_to_hex(rgba)
            }
        }
        Paint::LinearGradient { stops, angle, .. } => {
            let rad = angle.to_radians();
            let dx = rad.sin();
            let dy = -rad.cos();
            let x1 = 0.5 - dx * 0.5;
            let y1 = 0.5 - dy * 0.5;
            let x2 = 0.5 + dx * 0.5;
            let y2 = 0.5 + dy * 0.5;
            let stop_xml = format_stops(stops);
            defs.push(format!(
                r#"<linearGradient id="{id}" x1="{x1:.3}" y1="{y1:.3}" x2="{x2:.3}" y2="{y2:.3}">{stop_xml}</linearGradient>"#
            ));
            format!("url(#{id})")
        }
        Paint::RadialGradient {
            stops,
            center,
            radius,
            ..
        } => {
            let stop_xml = format_stops(stops);
            defs.push(format!(
                r#"<radialGradient id="{id}" cx="0" cy="0" r="1" gradientTransform="translate({:.3} {:.3}) scale({:.3} {:.3})">{stop_xml}</radialGradient>"#,
                center.x, center.y, radius.x, radius.y
            ));
            format!("url(#{id})")
        }
        Paint::Image {
            src, fit, opacity, ..
        } => {
            let ratio = match fit {
                PaintFit::Fill => "none",
                PaintFit::Fit => "xMidYMid meet",
                PaintFit::Crop | PaintFit::Tile => "xMidYMid slice",
            };
            let op = if *opacity < 0.999 {
                format!(r#" opacity="{opacity:.3}""#)
            } else {
                String::new()
            };
            defs.push(format!(
                r#"<pattern id="{id}" patternUnits="userSpaceOnUse" x="{ox:.2}" y="{oy:.2}" width="{w:.2}" height="{h:.2}"><image href="{}" width="{w:.2}" height="{h:.2}" preserveAspectRatio="{ratio}"{op}/></pattern>"#,
                xml_escape(src)
            ));
            format!("url(#{id})")
        }
    }
}

fn format_stops(stops: &[archa_models::GradientStop]) -> String {
    let mut sorted = stops.to_vec();
    sorted.sort_by(|a, b| a.position.total_cmp(&b.position));
    sorted
        .into_iter()
        .map(|s| {
            let rgba = oklch_to_rgba(s.color);
            let hex = rgba_to_hex(rgba);
            if rgba[3] < 0.999 {
                format!(
                    r#"<stop offset="{:.3}" stop-color="{hex}" stop-opacity="{:.3}"/>"#,
                    s.position.clamp(0.0, 1.0),
                    rgba[3]
                )
            } else {
                format!(
                    r#"<stop offset="{:.3}" stop-color="{hex}"/>"#,
                    s.position.clamp(0.0, 1.0)
                )
            }
        })
        .collect::<String>()
}

fn stroke_attr(strokes: &[Stroke]) -> String {
    strokes
        .iter()
        .find(|s| s.visible && s.width > 0.0)
        .map(|s| {
            format!(
                r#" stroke="{}" stroke-width="{:.2}""#,
                rgba_to_hex(oklch_to_rgba(s.color)),
                s.width
            )
        })
        .unwrap_or_default()
}

#[allow(clippy::too_many_arguments)]
fn style_attrs(
    fills: &[Paint],
    strokes: &[Stroke],
    id: &Id,
    defs: &mut Vec<String>,
    w: f64,
    h: f64,
    ox: f64,
    oy: f64,
) -> String {
    let fill = paint_attr(
        fills.iter().rev().find(|p| is_visible_paint(p)),
        &format!("p-{id}"),
        defs,
        w,
        h,
        ox,
        oy,
    );
    let stroke = stroke_attr(strokes);
    format!(r#" fill="{fill}"{stroke}"#)
}

fn filter_attr(effects: &[Effect], id: &Id, defs: &mut Vec<String>) -> String {
    let mut prims = String::new();
    for fx in effects {
        match fx {
            Effect::DropShadow(sh) if sh.visible => {
                let rgba = oklch_to_rgba(sh.color);
                let _ = write!(
                    prims,
                    r#"<feDropShadow dx="{:.2}" dy="{:.2}" stdDeviation="{:.2}" flood-color="{}" flood-opacity="{:.3}"/>"#,
                    sh.x,
                    sh.y,
                    sh.blur * 0.5,
                    rgba_to_hex(rgba),
                    rgba[3]
                );
            }
            Effect::LayerBlur(bl) if bl.visible && bl.radius > 0.0 => {
                let _ = write!(
                    prims,
                    r#"<feGaussianBlur stdDeviation="{:.2}"/>"#,
                    bl.radius * 0.5
                );
            }
            _ => {}
        }
    }
    if prims.is_empty() {
        return String::new();
    }
    let fid = format!("f-{id}");
    defs.push(format!(r#"<filter id="{fid}">{prims}</filter>"#));
    format!(r#" filter="url(#{fid})""#)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
