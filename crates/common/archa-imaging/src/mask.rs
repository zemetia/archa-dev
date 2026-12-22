//! Applies a single-channel foreground alpha mask onto a full-size RGBA image.
//! Mirrors Electron `removeBackground.ts` (`applyMask`).

use crate::{ImagingError, Result, RgbaImage};

/// Multiplies `image`'s existing alpha channel by a grayscale foreground `mask` (`mask_w` × `mask_h`),
/// bilinearly upscaling/downscaling the mask to match `image`'s dimensions.
pub fn apply_mask(image: &mut RgbaImage, mask: &[u8], mask_w: u32, mask_h: u32) -> Result<()> {
    let expected = mask_w as usize * mask_h as usize;
    if mask.len() != expected {
        return Err(ImagingError::BadBuffer {
            width: mask_w,
            height: mask_h,
            expected,
            got: mask.len(),
        });
    }
    let w = image.width();
    let h = image.height();
    if w == 0 || h == 0 || mask_w == 0 || mask_h == 0 {
        return Err(ImagingError::InvalidDimensions {
            width: if w == 0 || h == 0 { w } else { mask_w },
            height: if w == 0 || h == 0 { h } else { mask_h },
        });
    }

    let sample = |x: u32, y: u32| -> f32 {
        if mask_w == w && mask_h == h {
            return f32::from(mask[y as usize * mask_w as usize + x as usize]) / 255.0;
        }
        let fx = (f32::from(x as u16) + 0.5) * (mask_w as f32 / w as f32) - 0.5;
        let fy = (f32::from(y as u16) + 0.5) * (mask_h as f32 / h as f32) - 0.5;
        let x0 = fx.floor().clamp(0.0, (mask_w - 1) as f32) as usize;
        let y0 = fy.floor().clamp(0.0, (mask_h - 1) as f32) as usize;
        let x1 = (x0 + 1).min(mask_w as usize - 1);
        let y1 = (y0 + 1).min(mask_h as usize - 1);
        let tx = (fx - x0 as f32).clamp(0.0, 1.0);
        let ty = (fy - y0 as f32).clamp(0.0, 1.0);

        let mw = mask_w as usize;
        let m00 = f32::from(mask[y0 * mw + x0]);
        let m10 = f32::from(mask[y0 * mw + x1]);
        let m01 = f32::from(mask[y1 * mw + x0]);
        let m11 = f32::from(mask[y1 * mw + x1]);
        let top = m00 + (m10 - m00) * tx;
        let bot = m01 + (m11 - m01) * tx;
        (top + (bot - top) * ty) / 255.0
    };

    let pixels = image.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let idx = (y as usize * w as usize + x as usize) * 4;
            let m = sample(x, y);
            pixels[idx + 3] = (f32::from(pixels[idx + 3]) * m).round().clamp(0.0, 255.0) as u8;
        }
    }
    Ok(())
}
