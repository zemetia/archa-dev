//! Fractional crop rectangle and horizontal/vertical flip on raw RGBA buffers.

use crate::{ImagingError, Result, RgbaImage};

/// Part of the source picture shown, as fractions 0..=1 of its size (matches Electron `imageCropSchema`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Default for CropRect {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        }
    }
}

/// Crops `image` to the fractional rectangle `rect` (clamped inside image bounds, at least 1×1 px).
pub fn crop(image: &RgbaImage, rect: CropRect) -> Result<RgbaImage> {
    if !rect.x.is_finite()
        || !rect.y.is_finite()
        || !rect.width.is_finite()
        || !rect.height.is_finite()
    {
        return Err(ImagingError::InvalidCrop(
            "crop values must be finite numbers".to_owned(),
        ));
    }
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return Err(ImagingError::InvalidCrop(
            "crop width and height must be positive".to_owned(),
        ));
    }
    let w = image.width();
    let h = image.height();
    if w == 0 || h == 0 {
        return Err(ImagingError::InvalidDimensions {
            width: w,
            height: h,
        });
    }

    let rx = rect.x.clamp(0.0, 1.0);
    let ry = rect.y.clamp(0.0, 1.0);
    let rw = rect.width.clamp(0.0, 1.0 - rx);
    let rh = rect.height.clamp(0.0, 1.0 - ry);

    let px_x = ((rx * f64::from(w)).round() as u32).min(w - 1);
    let px_y = ((ry * f64::from(h)).round() as u32).min(h - 1);
    let px_w = ((rw * f64::from(w)).round() as u32).max(1).min(w - px_x);
    let px_h = ((rh * f64::from(h)).round() as u32).max(1).min(h - px_y);

    let src = image.pixels();
    let src_stride = w as usize * 4;
    let dst_stride = px_w as usize * 4;
    let mut out = vec![0u8; dst_stride * px_h as usize];

    for row in 0..px_h as usize {
        let src_start = (px_y as usize + row) * src_stride + px_x as usize * 4;
        let dst_start = row * dst_stride;
        out[dst_start..dst_start + dst_stride]
            .copy_from_slice(&src[src_start..src_start + dst_stride]);
    }

    RgbaImage::new(px_w, px_h, out)
}

/// Mirrors `image` horizontally (`flip_x`) and/or vertically (`flip_y`) in place.
pub fn flip(image: &mut RgbaImage, flip_x: bool, flip_y: bool) {
    if !flip_x && !flip_y {
        return;
    }
    let w = image.width() as usize;
    let h = image.height() as usize;
    if w == 0 || h == 0 {
        return;
    }
    let pixels = image.pixels_mut();
    let stride = w * 4;

    if flip_x {
        for y in 0..h {
            let row_start = y * stride;
            for x in 0..w / 2 {
                let left = row_start + x * 4;
                let right = row_start + (w - 1 - x) * 4;
                for c in 0..4 {
                    pixels.swap(left + c, right + c);
                }
            }
        }
    }

    if flip_y {
        for y in 0..h / 2 {
            let top = y * stride;
            let bot = (h - 1 - y) * stride;
            for i in 0..stride {
                pixels.swap(top + i, bot + i);
            }
        }
    }
}
