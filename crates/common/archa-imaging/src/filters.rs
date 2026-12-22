//! Image adjustments matching CSS filters and Electron `imageFiltersSchema`.

use crate::RgbaImage;

/// Picture adjustments (1 = neutral for brightness/contrast/saturation, 0 = neutral for grayscale/blur).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageFilters {
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub grayscale: f64,
    pub blur: f64,
}

impl Default for ImageFilters {
    fn default() -> Self {
        Self {
            brightness: 1.0,
            contrast: 1.0,
            saturation: 1.0,
            grayscale: 0.0,
            blur: 0.0,
        }
    }
}

impl ImageFilters {
    #[must_use]
    pub fn is_neutral(&self) -> bool {
        (self.brightness - 1.0).abs() < f64::EPSILON
            && (self.contrast - 1.0).abs() < f64::EPSILON
            && (self.saturation - 1.0).abs() < f64::EPSILON
            && self.grayscale.abs() < f64::EPSILON
            && self.blur.abs() < f64::EPSILON
    }
}

/// Applies brightness, contrast, saturation, grayscale, and blur in place.
pub fn apply_filters(image: &mut RgbaImage, filters: ImageFilters) {
    if filters.is_neutral() {
        return;
    }
    let brightness = filters.brightness.clamp(0.0, 2.0) as f32;
    let contrast = filters.contrast.clamp(0.0, 2.0) as f32;
    let saturation = filters.saturation.clamp(0.0, 2.0) as f32;
    let grayscale = filters.grayscale.clamp(0.0, 1.0) as f32;
    let blur = filters.blur.clamp(0.0, 100.0) as f32;

    let need_color = (brightness - 1.0).abs() > f32::EPSILON
        || (contrast - 1.0).abs() > f32::EPSILON
        || (saturation - 1.0).abs() > f32::EPSILON
        || grayscale > f32::EPSILON;

    if need_color {
        for px in image.pixels_mut().as_chunks_mut::<4>().0 {
            let mut r = f32::from(px[0]) / 255.0;
            let mut g = f32::from(px[1]) / 255.0;
            let mut b = f32::from(px[2]) / 255.0;

            // Brightness (CSS spec: linear multiplier).
            r *= brightness;
            g *= brightness;
            b *= brightness;

            // Contrast (CSS spec: pivot around 0.5).
            r = (r - 0.5) * contrast + 0.5;
            g = (g - 0.5) * contrast + 0.5;
            b = (b - 0.5) * contrast + 0.5;

            // Saturation (CSS Filter Effects matrix using Rec. 709 luma).
            if (saturation - 1.0).abs() > f32::EPSILON {
                let s = saturation;
                let nr =
                    (0.213 + 0.787 * s) * r + (0.715 - 0.715 * s) * g + (0.072 - 0.072 * s) * b;
                let ng =
                    (0.213 - 0.213 * s) * r + (0.715 + 0.285 * s) * g + (0.072 - 0.072 * s) * b;
                let nb =
                    (0.213 - 0.213 * s) * r + (0.715 - 0.715 * s) * g + (0.072 + 0.928 * s) * b;
                r = nr;
                g = ng;
                b = nb;
            }

            // Grayscale (CSS Filter Effects blend toward Rec. 709 luminance).
            if grayscale > f32::EPSILON {
                let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                r = r + (lum - r) * grayscale;
                g = g + (lum - g) * grayscale;
                b = b + (lum - b) * grayscale;
            }

            px[0] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
            px[1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
            px[2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    if blur >= 0.5 {
        let radius = blur.round() as usize;
        box_blur_rgba(image, radius.min(64));
    }
}

/// Separable box blur over RGBA channels (run twice to approximate Gaussian smoothing).
fn box_blur_rgba(image: &mut RgbaImage, radius: usize) {
    if radius == 0 || image.width() == 0 || image.height() == 0 {
        return;
    }
    let w = image.width() as usize;
    let h = image.height() as usize;
    let d = (2 * radius + 1) as f32;
    let mut tmp = vec![0u8; w * h * 4];
    let pixels = image.pixels_mut();

    for _pass in 0..2 {
        // Horizontal pass.
        for y in 0..h {
            let row = y * w * 4;
            for x in 0..w {
                let mut acc = [0.0f32; 4];
                for k in 0..=(2 * radius) {
                    let sx = (x + k).saturating_sub(radius).min(w - 1);
                    let idx = row + sx * 4;
                    for c in 0..4 {
                        acc[c] += f32::from(pixels[idx + c]);
                    }
                }
                let out_idx = row + x * 4;
                for c in 0..4 {
                    tmp[out_idx + c] = (acc[c] / d).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        // Vertical pass.
        for x in 0..w {
            for y in 0..h {
                let mut acc = [0.0f32; 4];
                for k in 0..=(2 * radius) {
                    let sy = (y + k).saturating_sub(radius).min(h - 1);
                    let idx = (sy * w + x) * 4;
                    for c in 0..4 {
                        acc[c] += f32::from(tmp[idx + c]);
                    }
                }
                let out_idx = (y * w + x) * 4;
                for c in 0..4 {
                    pixels[out_idx + c] = (acc[c] / d).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}
