//! Vector content-stream emitter for ArchaDev nodes.
//! CSS px (96/in) are converted to PDF pt (72/in) with top-down Y flipped to PDF bottom-up Y.

use std::fmt::Write as _;
use std::path::Path;

use archa_core::Id;
use archa_models::{
    Cap, Color, Document, Effect, FillRule, FontStyle, ImageFit, LineCap, LineJoin, Node, Paint,
    PaintFit, Stroke, StrokeAlign, TextAlign, TextEffectKind, TextSizing,
};

use crate::color::{oklch_to_rgba, to_gray};
use crate::pdf::fonts::FontRegistry;
use crate::pdf::images::{FitMode, ImageCache};
use crate::pdf::path::write_svg_path_to_pdf;
use crate::pdf::shadow::ShadowShape;
use crate::pdf::text::{PdfFont, display_lines};
use crate::pdf::writer::{PdfFormGroup, PdfShadeStop, PdfShading, pdf_escape};
use crate::pipeline::AssetResolver;
use crate::{ExportError, ExportJob, ExportPhase, ExportProgress, ExportQuality, Result};

const PX_TO_PT: f64 = 72.0 / 96.0;

pub struct PageBuilder<'a, 'f> {
    pub doc: &'a Document,
    pub quality: &'a ExportQuality,
    pub asset_dir: Option<&'a Path>,
    pub asset_resolver: Option<AssetResolver<'a>>,
    pub cache: &'a mut ImageCache,
    pub fonts: &'a mut FontRegistry<'f>,
    pub warnings: &'a mut Vec<String>,
    pub shadings: &'a mut Vec<PdfShading>,
    pub forms: &'a mut Vec<PdfFormGroup>,
    pub job: &'a ExportJob,
    pub on_progress: &'a mut dyn FnMut(ExportProgress),
    pub total_images: u32,
    pub images_done: u32,
    pub page_h_pt: f64,
    pub page_w_pt: f64,
    pub out: String,
    pub images: Vec<String>,
    pub opacities: Vec<u8>,
    pub shading_refs: Vec<String>,
    pub form_refs: Vec<String>,
}

impl PageBuilder<'_, '_> {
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

    fn shade_stop_color(&self, color: Color) -> Vec<f64> {
        let rgba = oklch_to_rgba(color);
        if self.quality.grayscale {
            vec![to_gray([rgba[0], rgba[1], rgba[2]])]
        } else {
            vec![rgba[0], rgba[1], rgba[2]]
        }
    }

    fn push_image_name(&mut self, name: &str) {
        if !self.images.iter().any(|n| n == name) {
            self.images.push(name.to_owned());
        }
    }

    fn push_shading(&mut self, shading: PdfShading) -> String {
        let name = shading.name().to_owned();
        self.shadings.push(shading);
        if !self.shading_refs.iter().any(|n| n == &name) {
            self.shading_refs.push(name.clone());
        }
        name
    }

    fn emit_rotation(&mut self, x: f64, y: f64, w: f64, h: f64, rotation_deg: f64) {
        if rotation_deg.abs() < 0.01 {
            return;
        }
        // ArchaDev rotation is clockwise in CSS Y-down space; in PDF Y-up space that is negative radians.
        let rad = -rotation_deg.to_radians();
        let (sin_a, cos_a) = rad.sin_cos();
        let cx = Self::tx(x + w * 0.5);
        let cy = self.page_h_pt - (y + h * 0.5) * PX_TO_PT;
        let _ = writeln!(
            self.out,
            "1 0 0 1 {cx:.3} {cy:.3} cm {cos_a:.5} {sin_a:.5} {:.5} {cos_a:.5} 0 0 cm 1 0 0 1 {:.3} {:.3} cm",
            -sin_a, -cx, -cy
        );
    }

    #[allow(clippy::many_single_char_names)]
    fn draw_drop_shadows(&mut self, effects: &[Effect], x: f64, y: f64, w: f64, h: f64, r: f64) {
        self.draw_shape_drop_shadows(effects, ShadowShape::RoundedRect { w, h, r }, x, y, w, h);
    }

    #[allow(clippy::many_single_char_names)]
    fn draw_shape_drop_shadows(
        &mut self,
        effects: &[Effect],
        shape: ShadowShape,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    ) {
        for fx in effects {
            if let Effect::DropShadow(sh) = fx
                && sh.visible
            {
                let rgba = oklch_to_rgba(sh.color);
                if rgba[3] <= 0.001 {
                    continue;
                }
                if sh.blur <= 0.5 {
                    self.out.push_str("q\n");
                    self.color_op(sh.color, true);
                    match shape {
                        ShadowShape::RoundedRect { r, .. } => {
                            self.write_rounded_rect_path(x + sh.x, y + sh.y, w, h, r);
                        }
                        ShadowShape::Ellipse { .. } => {
                            let path =
                                Self::fmt_ellipse_path(self.page_h_pt, x + sh.x, y + sh.y, w, h);
                            self.out.push_str(&path);
                        }
                    }
                    self.out.push_str("f\nQ\n");
                } else {
                    let (name, pad) = self.cache.embed_soft_shadow(
                        shape,
                        sh.blur,
                        [rgba[0], rgba[1], rgba[2]],
                        rgba[3],
                        self.quality.grayscale,
                        self.quality.effect_dpi,
                    );
                    self.push_image_name(&name);
                    let sx = x + sh.x - pad;
                    let sy = y + sh.y - pad;
                    let sw = w + pad * 2.0;
                    let sh_h = h + pad * 2.0;
                    let px = Self::tx(sx);
                    let py = self.ty(sy, sh_h);
                    let pw = sw * PX_TO_PT;
                    let ph = sh_h * PX_TO_PT;
                    let _ = writeln!(
                        self.out,
                        "q\n{pw:.3} 0 0 {ph:.3} {px:.3} {py:.3} cm /{name} Do\nQ"
                    );
                }
            }
        }
    }

    #[allow(clippy::many_single_char_names)]
    fn draw_path_drop_shadows(&mut self, effects: &[Effect], path_cmd: &str, fill_op: &str) {
        for fx in effects {
            if let Effect::DropShadow(sh) = fx
                && sh.visible
            {
                let rgba = oklch_to_rgba(sh.color);
                if rgba[3] <= 0.001 {
                    continue;
                }
                let shift_horiz_pt = sh.x * PX_TO_PT;
                let shift_vert_pt = -sh.y * PX_TO_PT;
                if sh.blur <= 0.5 {
                    self.out.push_str("q\n");
                    let _ = writeln!(
                        self.out,
                        "1 0 0 1 {shift_horiz_pt:.3} {shift_vert_pt:.3} cm"
                    );
                    self.color_op(sh.color, true);
                    self.out.push_str(path_cmd);
                    let _ = writeln!(self.out, "{fill_op}\nQ");
                } else {
                    // Multi-ring soft fallback for blurred arbitrary SVG paths.
                    let rings = 3u8;
                    for i in (0..rings).rev() {
                        let frac = f64::from(i + 1) / f64::from(rings);
                        let layer_alpha = rgba[3] * (0.45 / f64::from(rings));
                        let spread = sh.blur * 0.12 * frac * PX_TO_PT;
                        self.out.push_str("q\n");
                        self.push_opacity(layer_alpha);
                        if self.quality.grayscale {
                            let g = to_gray([rgba[0], rgba[1], rgba[2]]);
                            let _ = writeln!(self.out, "{g:.4} g");
                        } else {
                            let _ = writeln!(
                                self.out,
                                "{:.4} {:.4} {:.4} rg",
                                rgba[0], rgba[1], rgba[2]
                            );
                        }
                        let _ = writeln!(
                            self.out,
                            "1 0 0 1 {:.3} {:.3} cm",
                            shift_horiz_pt + spread,
                            shift_vert_pt - spread
                        );
                        self.out.push_str(path_cmd);
                        let _ = writeln!(self.out, "{fill_op}\nQ");
                    }
                }
            }
        }
    }

    #[allow(clippy::many_single_char_names)]
    fn draw_polygon_drop_shadows(&mut self, effects: &[Effect], path_cmd: &str) {
        self.draw_path_drop_shadows(effects, path_cmd, "f");
    }

    #[allow(clippy::too_many_arguments, clippy::many_single_char_names)]
    fn embed_and_draw_image(
        &mut self,
        src: &str,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fit: FitMode,
        corner_radius: f64,
        opacity: f64,
    ) -> Result<()> {
        self.images_done = self.images_done.saturating_add(1);
        (self.on_progress)(ExportProgress::new(
            &self.job.id,
            ExportPhase::Images,
            self.images_done,
            self.total_images.max(self.images_done),
        ));
        let embedded = match self.cache.embed(
            src,
            w,
            h,
            fit,
            self.quality,
            self.asset_dir,
            self.asset_resolver,
            self.job,
        ) {
            Ok(img) => img,
            Err(ExportError::Cancelled) => return Err(ExportError::Cancelled),
            Err(ExportError::ImageLoad { src: short, reason }) => {
                self.warnings
                    .push(format!("skipped image {short}: {reason}"));
                self.draw_missing_image_placeholder(x, y, w, h, corner_radius, opacity);
                return Ok(());
            }
            Err(ExportError::Encode(reason)) => {
                self.warnings
                    .push(format!("skipped image (encode failed): {reason}"));
                self.draw_missing_image_placeholder(x, y, w, h, corner_radius, opacity);
                return Ok(());
            }
            Err(other) => return Err(other),
        };
        self.push_image_name(&embedded.name);
        self.out.push_str("q\n");
        if opacity < 0.999 {
            self.push_opacity(opacity);
        }
        if corner_radius > 0.0 || fit == FitMode::Cover {
            self.write_rounded_rect_path(x, y, w, h, corner_radius);
            self.out.push_str("W n\n");
        }
        let d = embedded.dest;
        let px = Self::tx(x + d.dx);
        let py = self.ty(y + d.dy, d.dh);
        let pw = d.dw * PX_TO_PT;
        let ph = d.dh * PX_TO_PT;
        let _ = writeln!(
            self.out,
            "{pw:.3} 0 0 {ph:.3} {px:.3} {py:.3} cm /{} Do",
            embedded.name
        );
        self.out.push_str("Q\n");
        Ok(())
    }

    /// Draws an explicit visible placeholder for a broken/missing image so the export never hides failures silently.
    #[allow(clippy::many_single_char_names)]
    fn draw_missing_image_placeholder(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        corner_radius: f64,
        opacity: f64,
    ) {
        self.out.push_str("q\n");
        if opacity < 0.999 {
            self.push_opacity(opacity);
        }
        self.out.push_str("0.94 g\n");
        self.write_rounded_rect_path(x, y, w, h, corner_radius);
        self.out.push_str("f\n");

        self.out.push_str("0.60 G 0.75 w [4 3] 0 d\n");
        self.write_rounded_rect_path(x, y, w, h, corner_radius);
        self.out.push_str("S\n[] 0 d\n");

        let px0 = Self::tx(x);
        let py0 = self.ty(y, h);
        let px1 = px0 + w * PX_TO_PT;
        let py1 = py0 + h * PX_TO_PT;
        let _ = writeln!(
            self.out,
            "0.75 G 0.5 w {px0:.2} {py0:.2} m {px1:.2} {py1:.2} l {px0:.2} {py1:.2} m {px1:.2} {py0:.2} l S"
        );
        if w >= 64.0 && h >= 28.0 {
            let label = "Missing image";
            let font = PdfFont::Helvetica;
            self.fonts
                .used_base14
                .insert(font.resource_name().to_owned());
            let fs_pt = 9.0_f64;
            let tw = crate::pdf::text::measure_text_pt(label, font, fs_pt, 0.0);
            let lx = px0 + ((w * PX_TO_PT - tw) * 0.5).max(2.0);
            let ly = py0 + (h * PX_TO_PT - fs_pt) * 0.5;
            let _ = writeln!(
                self.out,
                "0.35 g BT /{} {fs_pt:.2} Tf {lx:.2} {ly:.2} Td ({label}) Tj ET",
                font.resource_name()
            );
        }
        self.out.push_str("Q\n");
    }

    /// Renders a container node (`Frame` / `Group`) with `opacity < 1` as an isolated
    /// PDF Transparency Group Form XObject so overlapping children do not double-alpha.
    fn draw_in_transparency_group(
        &mut self,
        opacity: f64,
        children: &[Id],
        ox: f64,
        oy: f64,
    ) -> Result<()> {
        let form_name = format!("Fm{}", self.forms.len());
        let mut sub_out = String::with_capacity(1024);
        let mut sub_images = Vec::new();
        let mut sub_opacities = Vec::new();
        let mut sub_shadings = Vec::new();
        let mut sub_forms = Vec::new();

        std::mem::swap(&mut self.out, &mut sub_out);
        std::mem::swap(&mut self.images, &mut sub_images);
        std::mem::swap(&mut self.opacities, &mut sub_opacities);
        std::mem::swap(&mut self.shading_refs, &mut sub_shadings);
        std::mem::swap(&mut self.form_refs, &mut sub_forms);

        let res = (|| -> Result<()> {
            for child in children {
                self.draw_node(child, ox, oy)?;
            }
            Ok(())
        })();

        std::mem::swap(&mut self.out, &mut sub_out);
        std::mem::swap(&mut self.images, &mut sub_images);
        std::mem::swap(&mut self.opacities, &mut sub_opacities);
        std::mem::swap(&mut self.shading_refs, &mut sub_shadings);
        std::mem::swap(&mut self.form_refs, &mut sub_forms);

        res?;
        self.forms.push(PdfFormGroup {
            name: form_name.clone(),
            bbox: [0.0, 0.0, self.page_w_pt, self.page_h_pt],
            content: sub_out.into_bytes(),
            images: sub_images,
            opacities: sub_opacities,
            shadings: sub_shadings,
            forms: sub_forms,
        });
        self.form_refs.push(form_name.clone());
        self.out.push_str("q\n");
        self.push_opacity(opacity);
        let _ = writeln!(self.out, "/{form_name} Do");
        self.out.push_str("Q\n");
        Ok(())
    }

    #[allow(clippy::too_many_lines, clippy::many_single_char_names)]
    pub fn draw_node(&mut self, id: &Id, ox: f64, oy: f64) -> Result<()> {
        let Some(node) = self.doc.node(id) else {
            return Ok(());
        };
        let b = node.base();
        if !b.visible {
            return Ok(());
        }
        let x = ox + b.x;
        let y = oy + b.y;
        let w = b.width;
        let h = b.height;

        self.out.push_str("q\n");
        if !matches!(node, Node::Connector(_)) {
            self.emit_rotation(x, y, w, h, b.rotation);
        }

        let is_container_with_opacity =
            b.opacity < 0.999 && matches!(node, Node::Frame(_) | Node::Group(_));
        if b.opacity < 0.999 && !is_container_with_opacity {
            self.push_opacity(b.opacity);
        }

        match node {
            Node::Frame(f) => {
                self.draw_drop_shadows(&f.visual.effects, x, y, w, h, f.corner_radius);
                if b.opacity < 0.999 {
                    let mut bg_out = String::new();
                    let mut fg_out = String::new();
                    let mut sub_images = Vec::new();
                    let mut sub_opacities = Vec::new();
                    let mut sub_shadings = Vec::new();
                    let mut sub_forms = Vec::new();
                    std::mem::swap(&mut self.out, &mut bg_out);
                    std::mem::swap(&mut self.images, &mut sub_images);
                    std::mem::swap(&mut self.opacities, &mut sub_opacities);
                    std::mem::swap(&mut self.shading_refs, &mut sub_shadings);
                    std::mem::swap(&mut self.form_refs, &mut sub_forms);

                    let res = (|| -> Result<()> {
                        self.draw_fills(&f.visual.fills, x, y, w, h, f.corner_radius)?;
                        self.draw_strokes(&f.visual.strokes, x, y, w, h, f.corner_radius);
                        if f.clip {
                            self.out.push_str("q\n");
                            self.write_rounded_rect_path(x, y, w, h, f.corner_radius);
                            self.out.push_str("W n\n");
                        }
                        for child in &f.children {
                            self.draw_node(child, x, y)?;
                        }
                        if f.clip {
                            self.out.push_str("Q\n");
                        }
                        Ok(())
                    })();

                    std::mem::swap(&mut self.out, &mut bg_out);
                    std::mem::swap(&mut self.images, &mut sub_images);
                    std::mem::swap(&mut self.opacities, &mut sub_opacities);
                    std::mem::swap(&mut self.shading_refs, &mut sub_shadings);
                    std::mem::swap(&mut self.form_refs, &mut sub_forms);
                    res?;

                    let form_name = format!("Fm{}", self.forms.len());
                    fg_out.push_str(&bg_out);
                    self.forms.push(PdfFormGroup {
                        name: form_name.clone(),
                        bbox: [0.0, 0.0, self.page_w_pt, self.page_h_pt],
                        content: fg_out.into_bytes(),
                        images: sub_images,
                        opacities: sub_opacities,
                        shadings: sub_shadings,
                        forms: sub_forms,
                    });
                    self.form_refs.push(form_name.clone());
                    self.push_opacity(b.opacity);
                    let _ = writeln!(self.out, "/{form_name} Do");
                } else {
                    self.draw_fills(&f.visual.fills, x, y, w, h, f.corner_radius)?;
                    self.draw_strokes(&f.visual.strokes, x, y, w, h, f.corner_radius);
                    if f.clip {
                        self.out.push_str("q\n");
                        self.write_rounded_rect_path(x, y, w, h, f.corner_radius);
                        self.out.push_str("W n\n");
                    }
                    for child in &f.children {
                        self.draw_node(child, x, y)?;
                    }
                    if f.clip {
                        self.out.push_str("Q\n");
                    }
                }
            }
            Node::Group(g) => {
                if b.opacity < 0.999 {
                    self.draw_in_transparency_group(b.opacity, &g.children, x, y)?;
                } else {
                    for child in &g.children {
                        self.draw_node(child, x, y)?;
                    }
                }
            }
            Node::Page(p) => {
                for child in &p.children {
                    self.draw_node(child, x, y)?;
                }
            }
            Node::Rect(r) => {
                self.draw_drop_shadows(&r.visual.effects, x, y, w, h, r.corner_radius);
                self.draw_fills(&r.visual.fills, x, y, w, h, r.corner_radius)?;
                self.draw_strokes(&r.visual.strokes, x, y, w, h, r.corner_radius);
            }
            Node::Ellipse(e) => {
                self.draw_shape_drop_shadows(
                    &e.visual.effects,
                    ShadowShape::Ellipse { w, h },
                    x,
                    y,
                    w,
                    h,
                );
                self.draw_ellipse(x, y, w, h, &e.visual.fills, &e.visual.strokes)?;
            }
            Node::Image(im) => {
                self.draw_drop_shadows(&im.visual.effects, x, y, w, h, im.corner_radius);
                let fit = match im.fit {
                    ImageFit::Fill => FitMode::Fill,
                    ImageFit::Fit => FitMode::Contain,
                    ImageFit::Crop => FitMode::Cover,
                };
                self.embed_and_draw_image(&im.src, x, y, w, h, fit, im.corner_radius, 1.0)?;
                self.draw_strokes(&im.visual.strokes, x, y, w, h, im.corner_radius);
            }
            Node::Text(t) => {
                // Distance from em middle to baseline (matches packages/render/src/text.ts MID_TO_BASELINE).
                const MID_TO_BASELINE: f64 = 0.365;
                let base_fill = t.visual.fills.iter().rev().find_map(|p| match p {
                    Paint::Solid {
                        color,
                        visible: true,
                    } => Some(*color),
                    _ => None,
                });
                let fs_pt = (t.font_size * PX_TO_PT).max(1.0);
                let ls_pt = t.letter_spacing * PX_TO_PT;
                let line_h_css = t.font_size * t.line_height.max(1.0);
                let paragraphs = display_lines(&t.text, t.text_case, t.list);
                let lines = if t.text_sizing == TextSizing::AutoWidth {
                    paragraphs
                } else {
                    self.wrap_lines_with_fonts(
                        &paragraphs,
                        w * PX_TO_PT,
                        &t.font_family,
                        t.font_weight,
                        t.font_style,
                        fs_pt,
                        ls_pt,
                    )
                };

                let mut char_cursor = 0usize;
                for (i, line) in lines.iter().enumerate() {
                    let advance_pt = self.fonts.measure_text_pt(
                        &t.font_family,
                        t.font_weight,
                        t.font_style,
                        line,
                        fs_pt,
                        ls_pt,
                    );
                    let lx = match t.text_align {
                        TextAlign::Center => {
                            Self::tx(x) + ((w * PX_TO_PT - advance_pt) * 0.5).max(0.0)
                        }
                        TextAlign::Right => Self::tx(x) + (w * PX_TO_PT - advance_pt).max(0.0),
                        TextAlign::Left => Self::tx(x),
                    };
                    #[allow(clippy::cast_precision_loss)]
                    let baseline_css = y
                        + (i as f64 * line_h_css)
                        + line_h_css * 0.5
                        + t.font_size * MID_TO_BASELINE;
                    let ly = self.page_h_pt - baseline_css * PX_TO_PT;

                    // Pick span fill color when the line starts inside a rich-text span.
                    let line_len = line.chars().count();
                    let span_fill = t.spans.iter().find_map(|sp| {
                        let start = sp.start as usize;
                        let end = sp.end as usize;
                        if char_cursor >= start && char_cursor < end {
                            sp.fills.as_ref()?.iter().rev().find_map(|p| match p {
                                Paint::Solid {
                                    color,
                                    visible: true,
                                } => Some(*color),
                                _ => None,
                            })
                        } else {
                            None
                        }
                    });
                    char_cursor = char_cursor.saturating_add(line_len + 1);
                    let line_fill = span_fill.or(base_fill);

                    // Emit text effect layers (Drop / Echo / Glitch / Outline / Background).
                    if let Some(fx) = &t.text_effect {
                        let dist_pt = (fx.offset / 100.0) * fs_pt * 0.25;
                        let rad = fx.direction.to_radians();
                        let off_horiz_pt = rad.cos() * dist_pt;
                        let off_vert_pt = -rad.sin() * dist_pt;
                        let opaque = (1.0 - fx.transparency / 100.0).clamp(0.0, 1.0);
                        match fx.kind {
                            TextEffectKind::Drop => {
                                self.out.push_str("q\n");
                                let c = fx.color.unwrap_or(Color {
                                    l: 0.0,
                                    c: 0.0,
                                    h: 0.0,
                                    a: opaque,
                                });
                                let mut sc = c;
                                sc.a *= opaque;
                                self.color_op(sc, true);
                                self.emit_shaped_line(
                                    &t.font_family,
                                    t.font_weight,
                                    t.font_style,
                                    line,
                                    lx + off_horiz_pt,
                                    ly + off_vert_pt,
                                    fs_pt,
                                    ls_pt,
                                );
                                self.out.push_str("Q\n");
                            }
                            TextEffectKind::Echo => {
                                let base_c = fx.color.or(line_fill).unwrap_or(Color {
                                    l: 0.0,
                                    c: 0.0,
                                    h: 0.0,
                                    a: 1.0,
                                });
                                for (step, alpha_mul) in [(2.0, 0.25), (1.0, 0.5)] {
                                    self.out.push_str("q\n");
                                    let mut ec = base_c;
                                    ec.a *= alpha_mul;
                                    self.color_op(ec, true);
                                    self.emit_shaped_line(
                                        &t.font_family,
                                        t.font_weight,
                                        t.font_style,
                                        line,
                                        lx + off_horiz_pt * step,
                                        ly + off_vert_pt * step,
                                        fs_pt,
                                        ls_pt,
                                    );
                                    self.out.push_str("Q\n");
                                }
                            }
                            TextEffectKind::Background if !line.trim().is_empty() => {
                                let pad = (fx.spread / 100.0) * t.font_size * 0.5;
                                let bw = advance_pt / PX_TO_PT + pad * 2.0;
                                let bh = line_h_css + pad * 0.6;
                                let bx = lx / PX_TO_PT - pad;
                                #[allow(clippy::cast_precision_loss)]
                                let by = y + (i as f64 * line_h_css) - pad * 0.3;
                                let br = bw.min(bh) * 0.5 * (fx.roundness / 100.0);
                                self.out.push_str("q\n");
                                let mut bc = fx.color.unwrap_or(Color {
                                    l: 0.9,
                                    c: 0.16,
                                    h: 98.0,
                                    a: 1.0,
                                });
                                bc.a *= opaque;
                                self.color_op(bc, true);
                                self.write_rounded_rect_path(bx, by, bw, bh, br);
                                self.out.push_str("f\nQ\n");
                            }
                            _ => {}
                        }
                    }

                    self.out.push_str("q\n");
                    if let Some(c) = line_fill {
                        self.color_op(c, true);
                        self.color_op(c, false);
                    } else {
                        let _ = writeln!(self.out, "0 g 0 G");
                    }
                    self.emit_shaped_line(
                        &t.font_family,
                        t.font_weight,
                        t.font_style,
                        line,
                        lx,
                        ly,
                        fs_pt,
                        ls_pt,
                    );
                    if t.underline {
                        let uy = ly - fs_pt * 0.12;
                        let stroke_w = (fs_pt * 0.06).max(0.5);
                        let _ = writeln!(
                            self.out,
                            "{stroke_w:.2} w {lx:.3} {uy:.3} m {:.3} {uy:.3} l S",
                            lx + advance_pt
                        );
                    }
                    if t.strikethrough {
                        let sy = ly + fs_pt * 0.30;
                        let stroke_w = (fs_pt * 0.06).max(0.5);
                        let _ = writeln!(
                            self.out,
                            "{stroke_w:.2} w {lx:.3} {sy:.3} m {:.3} {sy:.3} l S",
                            lx + advance_pt
                        );
                    }
                    self.out.push_str("Q\n");
                }
            }
            Node::Sticky(s) => {
                self.draw_drop_shadows(&s.visual.effects, x, y, w, h, 8.0);
                self.draw_fills(&s.visual.fills, x, y, w, h, 8.0)?;
                self.draw_strokes(&s.visual.strokes, x, y, w, h, 8.0);
                if !s.text.is_empty() {
                    let _ = writeln!(self.out, "0.1 g");
                    let fs_pt = (s.font_size.max(8.0)) * PX_TO_PT;
                    let line_h_pt = fs_pt * 1.3;
                    let pad = 12.0;
                    let max_w_pt = ((w - pad * 2.0).max(20.0)) * PX_TO_PT;
                    let paras: Vec<String> = s.text.split('\n').map(str::to_owned).collect();
                    let lines = self.wrap_lines_with_fonts(
                        &paras,
                        max_w_pt,
                        "Inter",
                        400,
                        FontStyle::Normal,
                        fs_pt,
                        0.0,
                    );
                    let lx = Self::tx(x + pad);
                    for (i, line) in lines.iter().enumerate() {
                        #[allow(clippy::cast_precision_loss)]
                        let ly = self.page_h_pt
                            - ((y + pad) * PX_TO_PT)
                            - fs_pt
                            - (i as f64 * line_h_pt);
                        self.emit_shaped_line(
                            "Inter",
                            400,
                            FontStyle::Normal,
                            line,
                            lx,
                            ly,
                            fs_pt,
                            0.0,
                        );
                    }
                }
            }
            Node::Polygon(p) => {
                let sides = p.sides.max(3);
                self.draw_polygon(
                    x,
                    y,
                    w,
                    h,
                    sides,
                    &p.visual.effects,
                    &p.visual.fills,
                    &p.visual.strokes,
                )?;
            }
            Node::Path(p) => {
                self.draw_path(
                    &p.d,
                    p.view_box,
                    x,
                    y,
                    w,
                    h,
                    p.fill_rule,
                    p.line_cap,
                    p.line_join,
                    &p.visual.effects,
                    &p.visual.fills,
                    &p.visual.strokes,
                )?;
            }
            Node::Embed(_) => {
                let _ = writeln!(self.out, "0.85 G 0.5 w");
                self.write_rounded_rect_path(x, y, w, h, 4.0);
                self.out.push_str("S\n");
            }
            Node::Connector(c) => {
                if let Some(s) = c.strokes.iter().find(|s| s.visible && s.width > 0.0) {
                    let sw = (s.width * PX_TO_PT).max(0.5);
                    self.color_op(s.color, false);
                    self.color_op(s.color, true);
                    let _ = writeln!(self.out, "{sw:.2} w 1 J 1 j");
                    let pts: Vec<(f64, f64)> = if c.points.len() >= 2 {
                        c.points
                            .iter()
                            .map(|pt| (Self::tx(x + pt.x), self.page_h_pt - (y + pt.y) * PX_TO_PT))
                            .collect()
                    } else {
                        vec![
                            (Self::tx(x), self.page_h_pt - y * PX_TO_PT),
                            (Self::tx(x + w), self.page_h_pt - (y + h) * PX_TO_PT),
                        ]
                    };
                    let _ = write!(self.out, "{:.2} {:.2} m ", pts[0].0, pts[0].1);
                    for p in &pts[1..] {
                        let _ = write!(self.out, "{:.2} {:.2} l ", p.0, p.1);
                    }
                    self.out.push_str("S\n");
                    if pts.len() >= 2 {
                        self.draw_cap(c.start_cap, pts[1], pts[0], sw);
                        self.draw_cap(c.end_cap, pts[pts.len() - 2], pts[pts.len() - 1], sw);
                    }
                }
            }
        }
        self.out.push_str("Q\n");
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_shaped_line(
        &mut self,
        family: &str,
        weight: u32,
        style: FontStyle,
        line: &str,
        lx: f64,
        ly: f64,
        fs_pt: f64,
        ls_pt: f64,
    ) {
        let runs = self
            .fonts
            .shape_line(family, weight, style, line, fs_pt, ls_pt);
        if runs.is_empty() {
            return;
        }
        let has_ls = ls_pt.abs() > 0.001;
        let _ = write!(self.out, "BT ");
        if has_ls {
            let _ = write!(self.out, "{ls_pt:.3} Tc ");
        }
        let _ = write!(self.out, "{lx:.2} {ly:.2} Td ");
        for run in &runs {
            let _ = write!(self.out, "/{} {fs_pt:.2} Tf ", run.resource_name);
            if run.is_embedded {
                let _ = write!(self.out, "<{}> Tj ", run.payload);
            } else {
                let esc = pdf_escape(&run.payload);
                let _ = write!(self.out, "({esc}) Tj ");
            }
        }
        if has_ls {
            self.out.push_str("0 Tc ");
        }
        self.out.push_str("ET\n");
    }

    #[allow(clippy::too_many_arguments)]
    fn wrap_lines_with_fonts(
        &self,
        paragraphs: &[String],
        max_width_pt: f64,
        family: &str,
        weight: u32,
        style: FontStyle,
        font_size_pt: f64,
        letter_spacing_pt: f64,
    ) -> Vec<String> {
        if max_width_pt <= font_size_pt {
            return paragraphs.to_vec();
        }
        let mut result = Vec::new();
        for para in paragraphs {
            if para.trim().is_empty() {
                result.push(String::new());
                continue;
            }
            let mut current = String::new();
            for word in para.split_whitespace() {
                if current.is_empty() {
                    if self.fonts.measure_text_pt(
                        family,
                        weight,
                        style,
                        word,
                        font_size_pt,
                        letter_spacing_pt,
                    ) <= max_width_pt
                    {
                        current.push_str(word);
                    } else {
                        let broken = self.break_long_word_with_fonts(
                            word,
                            max_width_pt,
                            family,
                            weight,
                            style,
                            font_size_pt,
                            letter_spacing_pt,
                        );
                        for (idx, chunk) in broken.into_iter().enumerate() {
                            if idx > 0 {
                                result.push(std::mem::take(&mut current));
                            }
                            current = chunk;
                        }
                    }
                    continue;
                }
                let candidate = format!("{current} {word}");
                if self.fonts.measure_text_pt(
                    family,
                    weight,
                    style,
                    &candidate,
                    font_size_pt,
                    letter_spacing_pt,
                ) <= max_width_pt
                {
                    current = candidate;
                } else {
                    result.push(std::mem::take(&mut current));
                    if self.fonts.measure_text_pt(
                        family,
                        weight,
                        style,
                        word,
                        font_size_pt,
                        letter_spacing_pt,
                    ) <= max_width_pt
                    {
                        current.push_str(word);
                    } else {
                        let broken = self.break_long_word_with_fonts(
                            word,
                            max_width_pt,
                            family,
                            weight,
                            style,
                            font_size_pt,
                            letter_spacing_pt,
                        );
                        for (idx, chunk) in broken.into_iter().enumerate() {
                            if idx > 0 {
                                result.push(std::mem::take(&mut current));
                            }
                            current = chunk;
                        }
                    }
                }
            }
            if !current.is_empty() {
                result.push(current);
            }
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn break_long_word_with_fonts(
        &self,
        word: &str,
        max_width_pt: f64,
        family: &str,
        weight: u32,
        style: FontStyle,
        font_size_pt: f64,
        letter_spacing_pt: f64,
    ) -> Vec<String> {
        let mut chunks = Vec::new();
        let mut cur = String::new();
        for ch in word.chars() {
            let mut next = cur.clone();
            next.push(ch);
            if !cur.is_empty()
                && self.fonts.measure_text_pt(
                    family,
                    weight,
                    style,
                    &next,
                    font_size_pt,
                    letter_spacing_pt,
                ) > max_width_pt
            {
                chunks.push(std::mem::take(&mut cur));
            }
            cur.push(ch);
        }
        if !cur.is_empty() {
            chunks.push(cur);
        }
        chunks
    }

    fn draw_cap(&mut self, cap: Cap, from: (f64, f64), to: (f64, f64), sw: f64) {
        let dx = to.0 - from.0;
        let dy = to.1 - from.1;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-3 {
            return;
        }
        let ux = dx / len;
        let uy = dy / len;
        match cap {
            Cap::None => {}
            Cap::Arrow => {
                let size = (sw * 4.5).max(5.0);
                let wing = size * 0.45;
                let bx = to.0 - ux * size;
                let by = to.1 - uy * size;
                let lx = bx - uy * wing;
                let ly = by + ux * wing;
                let rx = bx + uy * wing;
                let ry = by - ux * wing;
                let _ = writeln!(
                    self.out,
                    "{:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} l h f",
                    to.0, to.1, lx, ly, rx, ry
                );
            }
            Cap::Dot => {
                let r = (sw * 2.2).max(2.5);
                let k = r * 0.552_284_749_8;
                let (cx, cy) = to;
                let _ = writeln!(
                    self.out,
                    "{:.2} {:.2} m {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c h f",
                    cx + r,
                    cy,
                    cx + r,
                    cy + k,
                    cx + k,
                    cy + r,
                    cx,
                    cy + r,
                    cx - k,
                    cy + r,
                    cx - r,
                    cy + k,
                    cx - r,
                    cy,
                    cx - r,
                    cy - k,
                    cx - k,
                    cy - r,
                    cx,
                    cy - r,
                    cx + k,
                    cy - r,
                    cx + r,
                    cy - k,
                    cx + r,
                    cy
                );
            }
        }
    }

    #[allow(
        clippy::many_single_char_names,
        clippy::too_many_arguments,
        clippy::too_many_lines
    )]
    fn draw_fills_on_path(
        &mut self,
        fills: &[Paint],
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        corner_radius: f64,
        path_cmd: &str,
        fill_op: &str,
    ) -> Result<()> {
        for paint in fills {
            match paint {
                Paint::Solid {
                    color,
                    visible: true,
                } => {
                    self.out.push_str("q\n");
                    self.color_op(*color, true);
                    self.out.push_str(path_cmd);
                    let _ = writeln!(self.out, "{fill_op}\nQ");
                }
                Paint::LinearGradient {
                    stops,
                    angle,
                    visible: true,
                } => {
                    if stops.is_empty() {
                        continue;
                    }
                    let pdf_stops: Vec<PdfShadeStop> = stops
                        .iter()
                        .map(|s| PdfShadeStop {
                            position: s.position,
                            color: self.shade_stop_color(s.color),
                        })
                        .collect();
                    let avg_alpha = stops.iter().map(|s| s.color.a).sum::<f64>()
                        / f64::from(u32::try_from(stops.len()).unwrap_or(1));
                    let (x0, y0, x1, y1) = self.linear_gradient_coords(x, y, w, h, *angle);
                    let sh_name = format!("Sh{}", self.shadings.len());
                    let shading = PdfShading::Axial {
                        name: sh_name,
                        x0,
                        y0,
                        x1,
                        y1,
                        grayscale: self.quality.grayscale,
                        stops: pdf_stops,
                    };
                    let ref_name = self.push_shading(shading);
                    self.out.push_str("q\n");
                    if avg_alpha < 0.999 {
                        self.push_opacity(avg_alpha);
                    }
                    self.out.push_str(path_cmd);
                    let clip = if fill_op == "f*" { "W* n" } else { "W n" };
                    let _ = writeln!(self.out, "{clip}\n/{ref_name} sh\nQ");
                }
                Paint::RadialGradient {
                    stops,
                    center,
                    radius,
                    visible: true,
                } => {
                    if stops.is_empty() {
                        continue;
                    }
                    let pdf_stops: Vec<PdfShadeStop> = stops
                        .iter()
                        .map(|s| PdfShadeStop {
                            position: s.position,
                            color: self.shade_stop_color(s.color),
                        })
                        .collect();
                    let avg_alpha = stops.iter().map(|s| s.color.a).sum::<f64>()
                        / f64::from(u32::try_from(stops.len()).unwrap_or(1));
                    let cx = Self::tx(x + center.x * w);
                    let cy = self.page_h_pt - (y + center.y * h) * PX_TO_PT;
                    let r_pt = ((radius.x * w).max(radius.y * h) * PX_TO_PT).max(1.0);
                    let sh_name = format!("Sh{}", self.shadings.len());
                    let shading = PdfShading::Radial {
                        name: sh_name,
                        x0: cx,
                        y0: cy,
                        r0: 0.0,
                        x1: cx,
                        y1: cy,
                        r1: r_pt,
                        grayscale: self.quality.grayscale,
                        stops: pdf_stops,
                    };
                    let ref_name = self.push_shading(shading);
                    self.out.push_str("q\n");
                    if avg_alpha < 0.999 {
                        self.push_opacity(avg_alpha);
                    }
                    self.out.push_str(path_cmd);
                    let clip = if fill_op == "f*" { "W* n" } else { "W n" };
                    let _ = writeln!(self.out, "{clip}\n/{ref_name} sh\nQ");
                }
                Paint::Image {
                    src,
                    fit,
                    opacity,
                    visible: true,
                    ..
                } => {
                    let fit_mode = match fit {
                        PaintFit::Fill => FitMode::Fill,
                        PaintFit::Fit => FitMode::Contain,
                        PaintFit::Crop | PaintFit::Tile => FitMode::Cover,
                    };
                    self.embed_and_draw_image(src, x, y, w, h, fit_mode, corner_radius, *opacity)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Computes CSS linear-gradient endpoints in PDF coordinates (angle: 0 = to top, 90 = to right, 180 = to bottom).
    fn linear_gradient_coords(
        &self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        angle_deg: f64,
    ) -> (f64, f64, f64, f64) {
        let rad = angle_deg.to_radians();
        let dx = rad.sin();
        let dy = -rad.cos();
        let half_len = f64::midpoint(w * dx.abs(), h * dy.abs());
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let x0 = Self::tx(cx - dx * half_len);
        let y0 = self.page_h_pt - (cy - dy * half_len) * PX_TO_PT;
        let x1 = Self::tx(cx + dx * half_len);
        let y1 = self.page_h_pt - (cy + dy * half_len) * PX_TO_PT;
        (x0, y0, x1, y1)
    }

    #[allow(clippy::many_single_char_names)]
    fn draw_fills(
        &mut self,
        fills: &[Paint],
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        r: f64,
    ) -> Result<()> {
        let mut path = String::new();
        Self::fmt_rounded_rect_path(&mut path, self.page_h_pt, x, y, w, h, r);
        self.draw_fills_on_path(fills, x, y, w, h, r, &path, "f")
    }

    #[allow(clippy::many_single_char_names)]
    fn draw_strokes(&mut self, strokes: &[Stroke], x: f64, y: f64, w: f64, h: f64, r: f64) {
        if strokes.iter().all(|s| !s.visible || s.width <= 0.0) {
            return;
        }
        let mut path = String::new();
        Self::fmt_rounded_rect_path(&mut path, self.page_h_pt, x, y, w, h, r);
        self.draw_strokes_on_path(strokes, &path, "W n", false, (x, y, w, h), None);
    }

    #[allow(clippy::too_many_arguments, clippy::many_single_char_names)]
    fn draw_strokes_on_path(
        &mut self,
        strokes: &[Stroke],
        path_cmd: &str,
        clip_op: &str,
        force_center: bool,
        bounds: (f64, f64, f64, f64),
        cap_join: Option<(u8, u8)>,
    ) {
        for s in strokes {
            if !s.visible || s.width <= 0.0 {
                continue;
            }
            let align = if force_center {
                StrokeAlign::Center
            } else {
                s.align
            };
            let sw = (s.width * PX_TO_PT).max(0.25);
            self.out.push_str("q\n");
            match align {
                StrokeAlign::Center => {
                    self.color_op(s.color, false);
                    let _ = writeln!(self.out, "{sw:.3} w");
                }
                StrokeAlign::Inside => {
                    self.out.push_str(path_cmd);
                    let _ = writeln!(self.out, "{clip_op}");
                    self.color_op(s.color, false);
                    let _ = writeln!(self.out, "{:.3} w", sw * 2.0);
                }
                StrokeAlign::Outside => {
                    // Clip to the even-odd complement of the shape so only the outer half of a 2x stroke shows.
                    let pad = (s.width * 2.0 + 16.0).max(32.0);
                    let (bx, by, bw, bh) = bounds;
                    let ox = (bx - pad) * PX_TO_PT;
                    let oy = self.page_h_pt - (by + bh + pad) * PX_TO_PT;
                    let ow = (bw + pad * 2.0) * PX_TO_PT;
                    let oh = (bh + pad * 2.0) * PX_TO_PT;
                    let _ = writeln!(self.out, "{ox:.3} {oy:.3} {ow:.3} {oh:.3} re");
                    self.out.push_str(path_cmd);
                    self.out.push_str("W* n\n");
                    self.color_op(s.color, false);
                    let _ = writeln!(self.out, "{:.3} w", sw * 2.0);
                }
            }
            if let Some((cap_num, join_num)) = cap_join {
                let _ = writeln!(self.out, "{cap_num} J {join_num} j");
            }
            self.out.push_str(path_cmd);
            self.out.push_str("S\nQ\n");
        }
    }

    #[allow(clippy::many_single_char_names)]
    fn fmt_ellipse_path(page_h_pt: f64, x: f64, y: f64, w: f64, h: f64) -> String {
        let rx = w * PX_TO_PT * 0.5;
        let ry = h * PX_TO_PT * 0.5;
        let cx = Self::tx(x) + rx;
        let cy = (page_h_pt - (y + h) * PX_TO_PT) + ry;
        let k = 0.552_284_749_8;
        let kx = rx * k;
        let ky = ry * k;
        format!(
            "{:.3} {:.3} m {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c h\n",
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
        )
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
    ) -> Result<()> {
        let path = Self::fmt_ellipse_path(self.page_h_pt, x, y, w, h);
        self.draw_fills_on_path(fills, x, y, w, h, 0.0, &path, "f")?;
        self.draw_strokes_on_path(strokes, &path, "W n", false, (x, y, w, h), None);
        Ok(())
    }

    #[allow(clippy::too_many_arguments, clippy::many_single_char_names)]
    fn draw_polygon(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        sides: u32,
        effects: &[Effect],
        fills: &[Paint],
        strokes: &[Stroke],
    ) -> Result<()> {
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
                let _ = write!(path, "{px:.3} {py:.3} m ");
            } else {
                let _ = write!(path, "{px:.3} {py:.3} l ");
            }
        }
        path.push_str("h\n");
        self.draw_polygon_drop_shadows(effects, &path);
        self.draw_fills_on_path(fills, x, y, w, h, 0.0, &path, "f")?;
        self.draw_strokes_on_path(strokes, &path, "W n", false, (x, y, w, h), None);
        Ok(())
    }

    #[allow(clippy::too_many_arguments, clippy::many_single_char_names)]
    fn draw_path(
        &mut self,
        d: &str,
        view_box: archa_models::ViewBox,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill_rule: FillRule,
        line_cap: LineCap,
        line_join: LineJoin,
        effects: &[Effect],
        fills: &[Paint],
        strokes: &[Stroke],
    ) -> Result<()> {
        let mut path_cmd = String::new();
        let x_pt = Self::tx(x);
        let y_top_pt = self.page_h_pt - y * PX_TO_PT;
        if !write_svg_path_to_pdf(
            &mut path_cmd,
            d,
            view_box,
            x_pt,
            y_top_pt,
            w * PX_TO_PT,
            h * PX_TO_PT,
        ) {
            return Ok(());
        }
        let fill_op = match fill_rule {
            FillRule::Nonzero => "f",
            FillRule::Evenodd => "f*",
        };
        let clip_op = match fill_rule {
            FillRule::Nonzero => "W n",
            FillRule::Evenodd => "W* n",
        };
        self.draw_path_drop_shadows(effects, &path_cmd, fill_op);
        self.draw_fills_on_path(fills, x, y, w, h, 0.0, &path_cmd, fill_op)?;
        let cap_num = match line_cap {
            LineCap::Butt => 0,
            LineCap::Round => 1,
            LineCap::Square => 2,
        };
        let join_num = match line_join {
            LineJoin::Miter => 0,
            LineJoin::Round => 1,
            LineJoin::Bevel => 2,
        };
        self.draw_strokes_on_path(
            strokes,
            &path_cmd,
            clip_op,
            true,
            (x, y, w, h),
            Some((cap_num, join_num)),
        );
        Ok(())
    }

    #[allow(clippy::many_single_char_names)]
    fn write_rounded_rect_path(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64) {
        Self::fmt_rounded_rect_path(&mut self.out, self.page_h_pt, x, y, w, h, radius);
    }

    #[allow(clippy::many_single_char_names)]
    fn fmt_rounded_rect_path(
        out: &mut String,
        page_h_pt: f64,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        radius: f64,
    ) {
        let px = x * PX_TO_PT;
        let py = page_h_pt - (y + h) * PX_TO_PT;
        let pw = w * PX_TO_PT;
        let ph = h * PX_TO_PT;
        let r = (radius * PX_TO_PT).min(pw * 0.5).min(ph * 0.5).max(0.0);
        if r <= 0.01 {
            let _ = writeln!(out, "{px:.3} {py:.3} {pw:.3} {ph:.3} re");
            return;
        }
        let k = r * 0.552_284_749_8;
        let _ = writeln!(
            out,
            "{:.3} {:.3} m {:.3} {:.3} l {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c {:.3} {:.3} l {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c {:.3} {:.3} l {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c {:.3} {:.3} l {:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c h",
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
