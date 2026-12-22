//! Vector SVG renderer for documents and individual nodes.

use std::fmt::Write as _;

use archa_core::Id;
use archa_models::{Document, Node, Paint, Stroke, TextAlign};

use crate::color::{oklch_to_rgba, rgba_to_hex};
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
    let mut out = String::with_capacity(1024);
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w:.2}" height="{h:.2}" viewBox="0 0 {w:.2} {h:.2}">"#
    );
    write_node(doc, node_id, -b.x, -b.y, &mut out);
    out.push_str("</svg>");
    Ok(out)
}

#[allow(clippy::too_many_lines, clippy::many_single_char_names)]
fn write_node(doc: &Document, id: &Id, ox: f64, oy: f64, out: &mut String) {
    let Some(node) = doc.node(id) else {
        return;
    };
    let b = node.base();
    if !b.visible {
        return;
    }
    let x = ox + b.x;
    let y = oy + b.y;
    let w = b.width;
    let h = b.height;
    let opacity = if b.opacity < 0.999 {
        format!(r#" opacity="{:.3}""#, b.opacity.clamp(0.0, 1.0))
    } else {
        String::new()
    };

    match node {
        Node::Frame(f) => {
            let (fill, stroke) = style_attrs(&f.visual.fills, &f.visual.strokes);
            let rx = if f.corner_radius > 0.0 {
                format!(r#" rx="{:.2}""#, f.corner_radius)
            } else {
                String::new()
            };
            let _ = writeln!(out, r"  <g{opacity}>");
            let _ = writeln!(
                out,
                r#"    <rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}"{rx}{fill}{stroke}/>"#
            );
            for child in &f.children {
                write_node(doc, child, x, y, out);
            }
            out.push_str("  </g>\n");
        }
        Node::Group(g) => {
            let _ = writeln!(out, r"  <g{opacity}>");
            for child in &g.children {
                write_node(doc, child, x, y, out);
            }
            out.push_str("  </g>\n");
        }
        Node::Page(p) => {
            for child in &p.children {
                write_node(doc, child, ox, oy, out);
            }
        }
        Node::Rect(r) => {
            let (fill, stroke) = style_attrs(&r.visual.fills, &r.visual.strokes);
            let rx = if r.corner_radius > 0.0 {
                format!(r#" rx="{:.2}""#, r.corner_radius)
            } else {
                String::new()
            };
            let _ = writeln!(
                out,
                r#"  <rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}"{rx}{fill}{stroke}{opacity}/>"#
            );
        }
        Node::Ellipse(e) => {
            let (fill, stroke) = style_attrs(&e.visual.fills, &e.visual.strokes);
            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let rx = w * 0.5;
            let ry = h * 0.5;
            let _ = writeln!(
                out,
                r#"  <ellipse cx="{cx:.2}" cy="{cy:.2}" rx="{rx:.2}" ry="{ry:.2}"{fill}{stroke}{opacity}/>"#
            );
        }
        Node::Text(t) => {
            let fill = t
                .visual
                .fills
                .iter()
                .rev()
                .find_map(|p| match p {
                    Paint::Solid {
                        color,
                        visible: true,
                    } => Some(rgba_to_hex(oklch_to_rgba(*color))),
                    _ => None,
                })
                .unwrap_or_else(|| "#000000".to_owned());
            let anchor = match t.text_align {
                TextAlign::Center => "middle",
                TextAlign::Right => "end",
                TextAlign::Left => "start",
            };
            let tx = match t.text_align {
                TextAlign::Center => x + w * 0.5,
                TextAlign::Right => x + w,
                TextAlign::Left => x,
            };
            let ty = y + t.font_size;
            let escaped = xml_escape(&t.text);
            let _ = writeln!(
                out,
                r#"  <text x="{tx:.2}" y="{ty:.2}" font-family="{}" font-size="{:.2}" font-weight="{}" text-anchor="{anchor}" fill="{fill}"{opacity}>{escaped}</text>"#,
                xml_escape(&t.font_family),
                t.font_size,
                t.font_weight
            );
        }
        Node::Image(im) => {
            let _ = writeln!(
                out,
                r#"  <image href="{}" x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}"{opacity}/>"#,
                xml_escape(&im.src)
            );
        }
        Node::Path(p) => {
            let (fill, stroke) = style_attrs(&p.visual.fills, &p.visual.strokes);
            let _ = writeln!(
                out,
                r#"  <path d="{}" transform="translate({x:.2},{y:.2})"{fill}{stroke}{opacity}/>"#,
                xml_escape(&p.d)
            );
        }
        Node::Sticky(s) => {
            let (fill, stroke) = style_attrs(&s.visual.fills, &s.visual.strokes);
            let _ = writeln!(
                out,
                r#"  <rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" rx="8"{fill}{stroke}{opacity}/>"#
            );
        }
        Node::Polygon(p) => {
            let (fill, stroke) = style_attrs(&p.visual.fills, &p.visual.strokes);
            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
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
            let _ = writeln!(
                out,
                r#"  <polygon points="{}"{fill}{stroke}{opacity}/>"#,
                pts.join(" ")
            );
        }
        Node::Embed(_) => {
            let _ = writeln!(
                out,
                r##"  <rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" fill="none" stroke="#cccccc"{opacity}/>"##
            );
        }
        Node::Connector(c) => {
            let (_, stroke) = style_attrs(&[], &c.strokes);
            let _ = writeln!(
                out,
                r#"  <line x1="{x:.2}" y1="{y:.2}" x2="{:.2}" y2="{:.2}"{stroke}{opacity}/>"#,
                x + w,
                y + h
            );
        }
    }
}

fn style_attrs(fills: &[Paint], strokes: &[Stroke]) -> (String, String) {
    let fill = fills
        .iter()
        .rev()
        .find_map(|p| match p {
            Paint::Solid {
                color,
                visible: true,
            } => {
                let rgba = oklch_to_rgba(*color);
                Some(format!(r#" fill="{}""#, rgba_to_hex(rgba)))
            }
            _ => None,
        })
        .unwrap_or_else(|| r#" fill="none""#.to_owned());
    let stroke = strokes
        .iter()
        .find(|s| s.visible && s.width > 0.0)
        .map(|s| {
            format!(
                r#" stroke="{}" stroke-width="{:.2}""#,
                rgba_to_hex(oklch_to_rgba(s.color)),
                s.width
            )
        })
        .unwrap_or_default();
    (fill, stroke)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
