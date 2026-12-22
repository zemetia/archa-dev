use image::{RgbaImage as DynRgbaImage, imageops::FilterType};

use crate::{ImagingError, Result, RgbaImage};

/// Largest size that fits `max_w` x `max_h`, keeping the aspect ratio, never upscaling.
#[must_use]
pub fn fit_within(width: u32, height: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if width == 0 || height == 0 || (width <= max_w && height <= max_h) {
        return (width, height);
    }
    let scale = (f64::from(max_w) / f64::from(width)).min(f64::from(max_h) / f64::from(height));
    let scaled = |v: u32| ((f64::from(v) * scale).round() as u32).max(1);
    (scaled(width), scaled(height))
}

/// Resizes an [`RgbaImage`] to `(target_w, target_h)` using Catmull-Rom filtering.
pub fn resize(image: &RgbaImage, target_w: u32, target_h: u32) -> Result<RgbaImage> {
    if target_w == 0 || target_h == 0 {
        return Err(ImagingError::InvalidDimensions {
            width: target_w,
            height: target_h,
        });
    }
    if image.width() == target_w && image.height() == target_h {
        return Ok(image.clone());
    }
    let src = DynRgbaImage::from_raw(image.width(), image.height(), image.pixels().to_vec())
        .ok_or(ImagingError::InvalidDimensions {
            width: image.width(),
            height: image.height(),
        })?;
    let dst = image::imageops::resize(&src, target_w, target_h, FilterType::CatmullRom);
    RgbaImage::new(target_w, target_h, dst.into_raw())
}
