//! Vector content-stream emitter for ArchaDev nodes.
//! CSS px (96/in) are converted to PDF pt (72/in) with top-down Y flipped to PDF bottom-up Y.

use std::fmt::Write as _;
use std::path::Path;

use archa_core::Id;
use archa_models::{Color, Document, Node, Paint, Stroke, TextAlign};

use crate::ExportQuality;
use crate::color::{oklch_to_rgba, to_gray};
use crate::pdf::images::ImageCache;
use crate::pdf::writer::pdf_escape;

const PX_TO_PT: f64 = 72.0 / 96.0;

pub struct PageBuilder<'a> {
    pub doc: &'a Document,
    pub quality: &'a ExportQuality,
    pub asset_dir: Option<&'a Path>,
    pub cache: &'a mut ImageCache,
    pub page_h_pt: f64,
    pub out: String,
    pub images: Vec<String>,
    pub opacities: Vec<u8>,
}

impl PageBuilder<'_> {
    #[inline]
    fn tx(x: f64) -> f64 {
        x * PX_TO_PT
    }

    #[inline]
    fn ty(&self, y: f64, h: f64) -> f64 {
        self.page_h_pt - (y + h) * PX_TO_PT
    }

    fn push_opacity(&mut self, alpha: f64) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let pct = (alpha.clamp(0.0, 1.0) * 100.0).round() as u8;
        if pct >= 100 {
            return;
        }
        if !self.opacities.contains(&pct) {
            self.opacities.push(pct);
        }
        let _ = writeln!(self.out, "/GS{pct} gs");
    }

    fn color_op(&mut self, color: Color, fill: bool) {
        let rgba = oklch_to_rgba(color);
        if rgba[3] < 0.999 {
            self.push_opacity(rgba[3]);
        }
        if self.quality.grayscale {
            let g = to_gray([rgba[0], rgba[1], rgba[2]]);
            let op = if fill { "g" } else { "G" };
            let _ = writeln!(self.out, "{g:.4} {op}");
        } else {
            let op = if fill { "rg" } else { "RG" };
            let _ = writeln!(
                self.out,
                "{:.4} {:.4} {:.4} {op}",
                rgba[0], rgba[1], rgba[2]
            );
        }
    }

    fn push_image_name(&mut self, name: &str) {
        if !self.images.iter().any(|n| n == name) {
            self.images.push(name.to_owned());
        }
    }

    #[allow(clippy::too_many_lines, clippy::many_single_char_names)]
    pub fn draw_node(&mut self, id: &Id, ox: f64, oy: f64) {
        let Some(node) = self.doc.node(id) else {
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

        self.out.push_str("q\n");
        if b.opacity < 0.999 {
            self.push_opacity(b.opacity);
        }

        match node {
            Node::Frame(f) => {
                self.draw_fills(&f.visual.fills, x, y, w, h, f.corner_radius);
                self.draw_strokes(&f.visual.strokes, x, y, w, h, f.corner_radius);
                if f.clip {
                    self.write_rounded_rect_path(x, y, w, h, f.corner_radius);
                    self.out.push_str("W n\n");
                }
                for child in &f.children {
                    self.draw_node(child, x, y);
                }
            }
            Node::Group(g) => {
                for child in &g.children {
                    self.draw_node(child, x, y);
                }
            }
            Node::Page(p) => {
                for child in &p.children {
                    self.draw_node(child, x, y);
                }
            }
            Node::Rect(r) => {
                self.draw_fills(&r.visual.fills, x, y, w, h, r.corner_radius);
                self.draw_strokes(&r.visual.strokes, x, y, w, h, r.corner_radius);
            }
            Node::Ellipse(e) => {
                self.draw_ellipse(x, y, w, h, &e.visual.fills, &e.visual.strokes);
            }
            Node::Image(im) => {
                if let Some(name) = self
                    .cache
                    .embed(&im.src, w, h, self.quality, self.asset_dir)
                {
                    self.push_image_name(&name);
                    let px = Self::tx(x);
                    let py = self.ty(y, h);
                    let pw = w * PX_TO_PT;
                    let ph = h * PX_TO_PT;
                    let _ = writeln!(
                        self.out,
                        "q {pw:.2} 0 0 {ph:.2} {px:.2} {py:.2} cm /{name} Do Q"
                    );
                }
            }
            Node::Text(t) => {
                let fill = t.visual.fills.iter().rev().find_map(|p| match p {
                    Paint::Solid {
                        color,
                        visible: true,
                    } => Some(*color),
                    _ => None,
                });
                if let Some(c) = fill {
                    self.color_op(c, true);
                } else {
                    let _ = writeln!(self.out, "0 g");
                }
                let font = if t.font_weight >= 600 { "F2" } else { "F1" };
                let fs_pt = (t.font_size * PX_TO_PT).max(1.0);
                let line_h_pt = (t.font_size * t.line_height.max(1.0)) * PX_TO_PT;
                for (i, line) in t.text.lines().enumerate() {
                    #[allow(clippy::cast_precision_loss)]
                    let approx_w = line.chars().count() as f64 * fs_pt * 0.52;
                    let lx = match t.text_align {
                        TextAlign::Center => {
                            Self::tx(x) + ((w * PX_TO_PT - approx_w) * 0.5).max(0.0)
                        }
                        TextAlign::Right => Self::tx(x) + (w * PX_TO_PT - approx_w).max(0.0),
                        TextAlign::Left => Self::tx(x),
                    };
                    #[allow(clippy::cast_precision_loss)]
                    let ly = self.page_h_pt - (y * PX_TO_PT) - fs_pt - (i as f64 * line_h_pt);
                    let esc = pdf_escape(line);
                    let _ = writeln!(
                        self.out,
                        "BT /{font} {fs_pt:.2} Tf {lx:.2} {ly:.2} Td ({esc}) Tj ET"
                    );
                }
            }
            Node::Sticky(s) => {
                self.draw_fills(&s.visual.fills, x, y, w, h, 8.0);
                self.draw_strokes(&s.visual.strokes, x, y, w, h, 8.0);
                if !s.text.is_empty() {
                    let _ = writeln!(self.out, "0.1 g");
                    let fs_pt = 12.0 * PX_TO_PT;
                    let esc = pdf_escape(&s.text);
                    let lx = Self::tx(x + 12.0);
                    let ly = self.page_h_pt - ((y + 16.0) * PX_TO_PT) - fs_pt;
                    let _ = writeln!(
                        self.out,
                        "BT /F1 {fs_pt:.2} Tf {lx:.2} {ly:.2} Td ({esc}) Tj ET"
                    );
                }
            }
            Node::Polygon(p) => {
                let sides = p.sides.max(3);
                self.draw_polygon(x, y, w, h, sides, &p.visual.fills, &p.visual.strokes);
            }
            Node::Path(p) => {
                self.draw_strokes(&p.visual.strokes, x, y, w, h, 0.0);
            }
            Node::Embed(_) => {
                // Embed placeholder outline so layout bounds stay visible.
                let _ = writeln!(self.out, "0.85 G 0.5 w");
                self.write_rounded_rect_path(x, y, w, h, 4.0);
                self.out.push_str("S\n");
            }
            Node::Connector(c) => {
                if let Some(s) = c.strokes.iter().find(|s| s.visible) {
                    self.color_op(s.color, false);
                    let _ = writeln!(self.out, "{:.2} w", (s.width * PX_TO_PT).max(0.5));
                    let x1 = Self::tx(x);
                    let y1 = self.page_h_pt - y * PX_TO_PT;
                    let x2 = Self::tx(x + w);
                    let y2 = self.page_h_pt - (y + h) * PX_TO_PT;
                    let _ = writeln!(self.out, "{x1:.2} {y1:.2} m {x2:.2} {y2:.2} l S");
                }
            }
        }
        self.out.push_str("Q\n");
    }

    #[allow(clippy::many_single_char_names)]
    fn draw_fills(&mut self, fills: &[Paint], x: f64, y: f64, w: f64, h: f64, r: f64) {
        for paint in fills {
            match paint {
                Paint::Solid {
                    color,
                    visible: true,
                } => {
                    self.out.push_str("q\n");
                    self.color_op(*color, true);
                    self.write_rounded_rect_path(x, y, w, h, r);
                    self.out.push_str("f\nQ\n");
                }
                Paint::LinearGradient {
                    stops,
                    visible: true,
                    ..
                }
                | Paint::RadialGradient {
                    stops,
                    visible: true,
                    ..
                } => {
                    if let Some(first) = stops.first() {
                        self.out.push_str("q\n");
                        self.color_op(first.color, true);
                        self.write_rounded_rect_path(x, y, w, h, r);
                        self.out.push_str("f\nQ\n");
                    }
                }
                Paint::Image {
                    src,
                    opacity,
                    visible: true,
                    ..
                } => {
                    if let Some(name) = self.cache.embed(src, w, h, self.quality, self.asset_dir) {
                        self.push_image_name(&name);
                        self.out.push_str("q\n");
                        if *opacity < 0.999 {
                            self.push_opacity(*opacity);
                        }
                        if r > 0.0 {
                            self.write_rounded_rect_path(x, y, w, h, r);
                            self.out.push_str("W n\n");
                        }
                        let px = Self::tx(x);
                        let py = self.ty(y, h);
                        let pw = w * PX_TO_PT;
                        let ph = h * PX_TO_PT;
                        let _ = writeln!(
                            self.out,
                            "{pw:.2} 0 0 {ph:.2} {px:.2} {py:.2} cm /{name} Do"
                        );
                        self.out.push_str("Q\n");
                    }
                }
                _ => {}
            }
        }
    }

    #[allow(clippy::many_single_char_names)]
    fn draw_strokes(&mut self, strokes: &[Stroke], x: f64, y: f64, w: f64, h: f64, r: f64) {
        for s in strokes {
            if !s.visible || s.width <= 0.0 {
                continue;
            }
            self.out.push_str("q\n");
            self.color_op(s.color, false);
            let _ = writeln!(self.out, "{:.2} w", (s.width * PX_TO_PT).max(0.25));
            self.write_rounded_rect_path(x, y, w, h, r);
            self.out.push_str("S\nQ\n");
        }
    }

    #[allow(clippy::many_single_char_names)]
    fn draw_ellipse(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fills: &[Paint],
        strokes: &[Stroke],
    ) {
        let rx = w * PX_TO_PT * 0.5;
        let ry = h * PX_TO_PT * 0.5;
        let cx = Self::tx(x) + rx;
        let cy = self.ty(y, h) + ry;
        let k = 0.552_284_749_8;
        let kx = rx * k;
        let ky = ry * k;
        let path = format!(
            "{:.2} {:.2} m {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c h\n",
            cx + rx,
            cy,
            cx + rx,
            cy + ky,
            cx + kx,
            cy + ry,
            cx,
            cy + ry,
            cx - kx,
            cy + ry,
            cx - rx,
            cy + ky,
            cx - rx,
            cy,
            cx - rx,
            cy - ky,
            cx - kx,
            cy - ry,
            cx,
            cy - ry,
            cx + kx,
            cy - ry,
            cx + rx,
            cy - ky,
            cx + rx,
            cy
        );
        for paint in fills {
            if let Paint::Solid {
                color,
                visible: true,
            } = paint
            {
                self.out.push_str("q\n");
                self.color_op(*color, true);
                self.out.push_str(&path);
                self.out.push_str("f\nQ\n");
            }
        }
        for s in strokes {
            if s.visible && s.width > 0.0 {
                self.out.push_str("q\n");
                self.color_op(s.color, false);
                let _ = writeln!(self.out, "{:.2} w", (s.width * PX_TO_PT).max(0.25));
                self.out.push_str(&path);
                self.out.push_str("S\nQ\n");
            }
        }
    }

    #[allow(clippy::too_many_arguments, clippy::many_single_char_names)]
    fn draw_polygon(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        sides: u32,
        fills: &[Paint],
        strokes: &[Stroke],
    ) {
        let rx = w * PX_TO_PT * 0.5;
        let ry = h * PX_TO_PT * 0.5;
        let cx = Self::tx(x) + rx;
        let cy = self.ty(y, h) + ry;
        let mut path = String::new();
        for i in 0..sides {
            let angle = -std::f64::consts::FRAC_PI_2
                + (2.0 * std::f64::consts::PI * f64::from(i)) / f64::from(sides);
            let px = cx + rx * angle.cos();
            let py = cy - ry * angle.sin();
            if i == 0 {
                let _ = write!(path, "{px:.2} {py:.2} m ");
            } else {
                let _ = write!(path, "{px:.2} {py:.2} l ");
            }
        }
        path.push_str("h\n");
        for paint in fills {
            if let Paint::Solid {
                color,
                visible: true,
            } = paint
            {
                self.out.push_str("q\n");
                self.color_op(*color, true);
                self.out.push_str(&path);
                self.out.push_str("f\nQ\n");
            }
        }
        for s in strokes {
            if s.visible && s.width > 0.0 {
                self.out.push_str("q\n");
                self.color_op(s.color, false);
                let _ = writeln!(self.out, "{:.2} w", (s.width * PX_TO_PT).max(0.25));
                self.out.push_str(&path);
                self.out.push_str("S\nQ\n");
            }
        }
    }

    #[allow(clippy::many_single_char_names)]
    fn write_rounded_rect_path(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64) {
        let px = Self::tx(x);
        let py = self.ty(y, h);
        let pw = w * PX_TO_PT;
        let ph = h * PX_TO_PT;
        let r = (radius * PX_TO_PT).min(pw * 0.5).min(ph * 0.5).max(0.0);
        if r <= 0.01 {
            let _ = writeln!(self.out, "{px:.2} {py:.2} {pw:.2} {ph:.2} re");
            return;
        }
        let k = r * 0.552_284_749_8;
        let _ = writeln!(
            self.out,
            "{:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} l {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} l {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} l {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c h",
            px + r,
            py,
            px + pw - r,
            py,
            px + pw - r + k,
            py,
            px + pw,
            py + r - k,
            px + pw,
            py + r,
            px + pw,
            py + ph - r,
            px + pw,
            py + ph - r + k,
            px + pw - r + k,
            py + ph,
            px + pw - r,
            py + ph,
            px + r,
            py + ph,
            px + r - k,
            py + ph,
            px,
            py + ph - r + k,
            px,
            py + ph - r,
            px,
            py + r,
            px,
            py + r - k,
            px + r - k,
            py,
            px + r,
            py
        );
    }
}
