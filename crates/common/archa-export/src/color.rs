//! OKLCH -> sRGB color conversion shared by PDF and SVG exporters.

use archa_models::Color;

/// Converts an OKLCH color (L 0..1, C 0..0.5, H degrees, A 0..1) into clamped sRGB (0..1) + alpha.
#[must_use]
pub fn oklch_to_rgba(color: Color) -> [f64; 4] {
    let h_rad = color.h.to_radians();
    let ok_a = color.c * h_rad.cos();
    let ok_b = color.c * h_rad.sin();

    let l_ = color.l + 0.396_337_777_4 * ok_a + 0.215_803_757_3 * ok_b;
    let m_ = color.l - 0.105_561_345_8 * ok_a - 0.063_854_172_8 * ok_b;
    let s_ = color.l - 0.089_484_177_5 * ok_a - 1.291_485_548_0 * ok_b;

    let l_cubed = l_ * l_ * l_;
    let m_cubed = m_ * m_ * m_;
    let s_cubed = s_ * s_ * s_;

    let r_lin = 4.076_741_662_1 * l_cubed - 3.307_711_591_3 * m_cubed + 0.230_969_929_2 * s_cubed;
    let g_lin = -1.268_438_004_6 * l_cubed + 2.609_757_401_1 * m_cubed - 0.341_319_396_5 * s_cubed;
    let b_lin = -0.004_196_086_3 * l_cubed - 0.703_418_614_7 * m_cubed + 1.707_614_701_0 * s_cubed;

    [
        linear_to_srgb(r_lin),
        linear_to_srgb(g_lin),
        linear_to_srgb(b_lin),
        color.a.clamp(0.0, 1.0),
    ]
}

fn linear_to_srgb(v: f64) -> f64 {
    let x = v.clamp(0.0, 1.0);
    if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

/// Converts sRGB (0..1) into relative luminance grayscale (matches Electron 1.20.0 `grayCss`).
#[must_use]
pub fn to_gray(rgb: [f64; 3]) -> f64 {
    (0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]).clamp(0.0, 1.0)
}

/// Formats an RGBA color as `#rrggbb` (alpha handled separately by callers).
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn rgba_to_hex(rgba: [f64; 4]) -> String {
    let red = (rgba[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let green = (rgba[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let blue = (rgba[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{red:02x}{green:02x}{blue:02x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_and_black_roundtrip() {
        let white = oklch_to_rgba(Color {
            l: 1.0,
            c: 0.0,
            h: 0.0,
            a: 1.0,
        });
        assert_eq!(rgba_to_hex(white), "#ffffff");
        let black = oklch_to_rgba(Color {
            l: 0.0,
            c: 0.0,
            h: 0.0,
            a: 1.0,
        });
        assert_eq!(rgba_to_hex(black), "#000000");
    }
}
