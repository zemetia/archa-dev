use image::{RgbaImage, imageops::FilterType};

use crate::{BgError, Result};

/// Preprocessed NCHW tensor `[1, 3, size, size]` ready for ONNX inference.
#[derive(Clone, Debug)]
pub struct PreprocessedTensor {
    pub size: u32,
    pub data: Vec<f32>,
}

/// Resizes an RGBA image to `size x size` and normalizes RGB into planar NCHW `[1, 3, size, size]`.
/// Mirrors Electron (`rgbOf` + `ml-host.ts`): `(channel / 255.0 - mean[c]) / std[c]`.
pub fn preprocess_rgba(
    image: &RgbaImage,
    size: u32,
    mean: [f32; 3],
    std: [f32; 3],
) -> Result<PreprocessedTensor> {
    if image.width() == 0 || image.height() == 0 || size == 0 {
        return Err(BgError::Decode("image dimensions must be > 0".into()));
    }

    let resized = if image.width() == size && image.height() == size {
        image.as_raw().clone()
    } else {
        image::imageops::resize(image, size, size, FilterType::Triangle).into_raw()
    };

    let plane = (size as usize) * (size as usize);
    let mut data = vec![0.0_f32; 3 * plane];
    let (r_plane, rest) = data.split_at_mut(plane);
    let (g_plane, b_plane) = rest.split_at_mut(plane);

    for (i, px) in resized.as_chunks::<4>().0.iter().enumerate() {
        r_plane[i] = (f32::from(px[0]) / 255.0 - mean[0]) / std[0];
        g_plane[i] = (f32::from(px[1]) / 255.0 - mean[1]) / std[1];
        b_plane[i] = (f32::from(px[2]) / 255.0 - mean[2]) / std[2];
    }

    Ok(PreprocessedTensor { size, data })
}

pub fn decode_image_bytes(bytes: &[u8]) -> Result<RgbaImage> {
    let dynamic = image::load_from_memory(bytes).map_err(|e| BgError::Decode(e.to_string()))?;
    Ok(dynamic.to_rgba8())
}
