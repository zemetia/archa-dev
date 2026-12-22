//! Efficient Gaussian-blurred drop-shadow rasterizer for PDF export.
//!
//! Hard shadows (`blur <= 0.5`) are emitted directly as pure vector paths by `draw.rs`.
//! Soft shadows (`blur > 0.5`) are rendered as a compact constant-color Image XObject
//! paired with a FlateDecode 8-bit `/SMask` alpha mask computed from a signed distance
//! field + 3-pass separable box blur (within <1% of a true Gaussian with `sigma = blur / 2`).
//! Resolution scales with `effect_dpi` and caps maximum bitmap dimensions so shadows stay
//! silky smooth while adding only a few kilobytes to the exported PDF.

use crate::pdf::writer::{PdfImage, deflate_level9};

/// Rasterized soft drop shadow ready to embed and place at `(pad_left, pad_top)` around the node.
pub struct RasterShadow {
    pub image: PdfImage,
    /// Padding around the node box in CSS px on every side.
    pub pad_css: f64,
    /// Cache key uniquely describing the shadow geometry and quality settings.
    pub cache_key: String,
}

#[derive(Clone, Copy)]
pub enum ShadowShape {
    RoundedRect { w: f64, h: f64, r: f64 },
    Ellipse { w: f64, h: f64 },
}

impl ShadowShape {
    fn dims(self) -> (f64, f64) {
        match self {
            Self::RoundedRect { w, h, .. } | Self::Ellipse { w, h } => (w, h),
        }
    }

    fn key_part(self) -> String {
        match self {
            Self::RoundedRect { w, h, r } => format!("rr:{w:.1}x{h:.1}r{r:.1}"),
            Self::Ellipse { w, h } => format!("el:{w:.1}x{h:.1}"),
        }
    }
}

/// Computes the scale factor and padding for a blurred drop shadow given `effect_dpi`.
#[must_use]
pub fn shadow_metrics(w: f64, h: f64, blur: f64, effect_dpi: u32) -> (f64, f64, u32, u32) {
    let sigma_css = (blur * 0.5).max(0.5);
    let pad_css = (sigma_css * 3.0).ceil();
    let total_w = (w + pad_css * 2.0).max(1.0);
    let total_h = (h + pad_css * 2.0).max(1.0);

    // Smooth blurs are low-frequency signals; cap resolution per preset so PDFs stay small.
    let (base_scale, max_dim) = if effect_dpi <= 96 {
        (0.18_f64, 96.0_f64)
    } else if effect_dpi <= 150 {
        (0.35_f64, 192.0_f64)
    } else if effect_dpi <= 220 {
        (0.65_f64, 384.0_f64)
    } else {
        (1.0_f64, 640.0_f64)
    };

    let fit_scale = (max_dim / total_w.max(total_h)).min(1.0);
    let scale = base_scale.min(fit_scale).clamp(0.15, 1.0);

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let px_w = (total_w * scale).round().clamp(4.0, max_dim) as u32;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let px_h = (total_h * scale).round().clamp(4.0, max_dim) as u32;
    (pad_css, scale, px_w, px_h)
}

/// Builds a compact cache key for deduplicating identical soft shadows.
#[must_use]
pub fn shadow_cache_key(
    shape: ShadowShape,
    blur: f64,
    rgb: [f64; 3],
    alpha: f64,
    grayscale: bool,
    effect_dpi: u32,
) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let q_byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "sh|{}|b{blur:.1}|c{},{},{},{}|g{}|d{effect_dpi}",
        shape.key_part(),
        q_byte(rgb[0]),
        q_byte(rgb[1]),
        q_byte(rgb[2]),
        q_byte(alpha),
        u8::from(grayscale),
    )
}

/// Renders a blurred drop shadow as a constant-color PDF image XObject with a FlateDecode SMask.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::many_single_char_names
)]
pub fn render_soft_shadow(
    name: String,
    shape: ShadowShape,
    blur: f64,
    rgb: [f64; 3],
    alpha: f64,
    grayscale: bool,
    effect_dpi: u32,
) -> RasterShadow {
    let (w, h) = shape.dims();
    let (pad_css, scale, px_w, px_h) = shadow_metrics(w, h, blur, effect_dpi);
    let cache_key = shadow_cache_key(shape, blur, rgb, alpha, grayscale, effect_dpi);

    let iw = px_w as usize;
    let ih = px_h as usize;
    let total_w = (w + pad_css * 2.0).max(1.0);
    let total_h = (h + pad_css * 2.0).max(1.0);
    let sx = total_w / f64::from(px_w);
    let sy = total_h / f64::from(px_h);
    let aa = sx.max(sy).max(0.5);

    // 1. Sample anti-aliased silhouette coverage into a floating-point alpha buffer.
    let mut buf = vec![0.0_f32; iw * ih];
    let half_w = w * 0.5;
    let half_h = h * 0.5;
    let cx = pad_css + half_w;
    let cy = pad_css + half_h;

    for iy in 0..ih {
        let py = (iy as f64 + 0.5) * sy;
        let dy = (py - cy).abs();
        for ix in 0..iw {
            let px = (ix as f64 + 0.5) * sx;
            let dx = (px - cx).abs();
            let dist = match shape {
                ShadowShape::RoundedRect { r, .. } => {
                    let rr = r.clamp(0.0, half_w.min(half_h));
                    let qx = dx - (half_w - rr);
                    let qy = dy - (half_h - rr);
                    let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
                    let inside = qx.max(qy).min(0.0);
                    out + inside - rr
                }
                ShadowShape::Ellipse { .. } => {
                    let rx = half_w.max(0.5);
                    let ry = half_h.max(0.5);
                    let nx = dx / rx;
                    let ny = dy / ry;
                    let d = (nx * nx + ny * ny).sqrt();
                    (d - 1.0) * rx.min(ry)
                }
            };
            let cov = ((0.5 - dist / aa).clamp(0.0, 1.0)) as f32;
            buf[iy * iw + ix] = cov;
        }
    }

    // 2. 3-pass separable box blur approximating a Gaussian with sigma = (blur * 0.5) * scale.
    let sigma_px = ((blur * 0.5) * scale).max(0.5);
    let radii = box_blur_radii(sigma_px, 3);
    let mut tmp = vec![0.0_f32; iw * ih];
    for r in radii {
        if r > 0 {
            box_blur_h(&buf, &mut tmp, iw, ih, r);
            box_blur_v(&tmp, &mut buf, iw, ih, r);
        }
    }

    // 3. Encode 8-bit SMask alpha channel scaled by shadow color alpha.
    let alpha_scale = alpha.clamp(0.0, 1.0) as f32;
    let mut mask_raw = Vec::with_capacity(iw * ih);
    for &v in &buf {
        let byte = (v * alpha_scale * 255.0).round().clamp(0.0, 255.0) as u8;
        mask_raw.push(byte);
    }
    let smask = deflate_level9(&mask_raw);

    // 4. 1x1 constant-color RGB or Gray base image; PDF maps SMask independently onto the unit square.
    let (color_space, raw_color) = if grayscale {
        let g = (crate::color::to_gray(rgb) * 255.0)
            .round()
            .clamp(0.0, 255.0) as u8;
        ("/DeviceGray", vec![g])
    } else {
        let r = (rgb[0] * 255.0).round().clamp(0.0, 255.0) as u8;
        let g = (rgb[1] * 255.0).round().clamp(0.0, 255.0) as u8;
        let b = (rgb[2] * 255.0).round().clamp(0.0, 255.0) as u8;
        ("/DeviceRGB", vec![r, g, b])
    };
    let data = deflate_level9(&raw_color);

    RasterShadow {
        image: PdfImage {
            name,
            width: 1,
            height: 1,
            color_space,
            filter: "/FlateDecode",
            data,
            smask: Some(smask),
            smask_dims: Some((px_w, px_h)),
        },
        pad_css,
        cache_key,
    }
}

/// Computes integer box-blur radii for `n` passes approximating a Gaussian of std-dev `sigma`.
/// (Kovesi / Ivan Kutskir standard formula.)
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn box_blur_radii(sigma: f64, n: usize) -> [usize; 3] {
    let n_f = n as f64;
    let w_ideal = ((12.0 * sigma * sigma / n_f) + 1.0).sqrt();
    let mut wl = w_ideal.floor() as usize;
    if wl.is_multiple_of(2) {
        wl = wl.saturating_sub(1);
    }
    let wu = wl + 2;
    let wl_f = wl as f64;
    let m_ideal = (12.0 * sigma * sigma - n_f * wl_f * wl_f - 4.0 * n_f * wl_f - 3.0 * n_f)
        / (-4.0 * wl_f - 4.0);
    let m = m_ideal.round().clamp(0.0, n_f) as usize;
    let mut out = [0usize; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        let w = if i < m { wl } else { wu };
        *slot = (w.saturating_sub(1)) / 2;
    }
    out
}

#[allow(clippy::cast_precision_loss)]
fn box_blur_h(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let inv = 1.0 / (r * 2 + 1) as f32;
    for y in 0..h {
        let row = y * w;
        let mut sum = 0.0_f32;
        // Outside left edge is 0 (transparent shadow padding).
        for x in 0..=r.min(w - 1) {
            sum += src[row + x];
        }
        for x in 0..w {
            dst[row + x] = sum * inv;
            let add_x = x + r + 1;
            if add_x < w {
                sum += src[row + add_x];
            }
            if x >= r {
                sum -= src[row + x - r];
            }
        }
    }
}

#[allow(clippy::cast_precision_loss)]
fn box_blur_v(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let inv = 1.0 / (r * 2 + 1) as f32;
    for x in 0..w {
        let mut sum = 0.0_f32;
        for y in 0..=r.min(h - 1) {
            sum += src[y * w + x];
        }
        for y in 0..h {
            dst[y * w + x] = sum * inv;
            let add_y = y + r + 1;
            if add_y < h {
                sum += src[add_y * w + x];
            }
            if y >= r {
                sum -= src[(y - r) * w + x];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_shadow_is_compact_and_feathered() {
        let sh = render_soft_shadow(
            "Im0".to_owned(),
            ShadowShape::RoundedRect {
                w: 600.0,
                h: 343.0,
                r: 20.0,
            },
            40.0,
            [0.05, 0.08, 0.25],
            0.35,
            false,
            150,
        );
        assert!(sh.image.smask.is_some());
        let smask_len = sh.image.smask.as_ref().map_or(0, Vec::len);
        // Constant color base + feathered mask should stay very small.
        assert!(
            sh.image.data.len() < 32,
            "1x1 base rgb len={}",
            sh.image.data.len()
        );
        assert_eq!((sh.image.width, sh.image.height), (1, 1));
        assert!(smask_len < 8_192, "smask len={smask_len}");
        let (sw, sh_h) = sh.image.smask_dims.expect("expected smask_dims");
        assert!(sw <= 192 && sh_h <= 192, "smask dims={sw}x{sh_h}");
    }

    #[test]
    fn higher_preset_increases_shadow_resolution() {
        let (_, _, dw, _) = shadow_metrics(600.0, 343.0, 40.0, 96);
        let (_, _, sw, _) = shadow_metrics(600.0, 343.0, 40.0, 150);
        let (_, _, hw, _) = shadow_metrics(600.0, 343.0, 40.0, 220);
        let (_, _, pw, _) = shadow_metrics(600.0, 343.0, 40.0, 300);
        assert!(dw < sw && sw < hw && hw < pw, "{dw} < {sw} < {hw} < {pw}");
    }
}
