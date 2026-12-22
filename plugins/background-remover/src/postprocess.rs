use std::io::Cursor;

use image::{GrayImage, ImageFormat, RgbaImage, imageops::FilterType};

use crate::{BgError, Result};

/// Minimum mean mask value (out of 255) before returning [`BgError::NoSubject`].
/// Ported from Electron `removeBackground.ts`: `if (sum / mask.length < 2)`.
pub const MIN_SUBJECT_MEAN: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PostprocessParams {
    pub threshold: f32,
    pub feather: f32,
    pub refine_edges: bool,
    pub decontaminate: bool,
}

impl Default for PostprocessParams {
    fn default() -> Self {
        Self {
            threshold: 0.5,
            feather: 0.0,
            refine_edges: true,
            decontaminate: true,
        }
    }
}

pub fn raw_output_to_mask(output: &[f32], is_logits: bool) -> Vec<u8> {
    output
        .iter()
        .map(|&v| {
            let p = if is_logits {
                1.0 / (1.0 + (-v).exp())
            } else {
                v.clamp(0.0, 1.0)
            };
            (p * 255.0).round().clamp(0.0, 255.0) as u8
        })
        .collect()
}

pub fn check_subject_present(mask: &[u8]) -> Result<()> {
    if mask.is_empty() {
        return Err(BgError::NoSubject);
    }
    let sum: u64 = mask.iter().map(|&v| u64::from(v)).sum();
    #[allow(clippy::cast_precision_loss)]
    let mean = sum as f64 / mask.len() as f64;
    if mean < MIN_SUBJECT_MEAN {
        return Err(BgError::NoSubject);
    }
    Ok(())
}

pub fn upscale_mask(mask: &[u8], src_size: u32, dst_w: u32, dst_h: u32) -> Result<Vec<u8>> {
    if src_size == dst_w && src_size == dst_h {
        return Ok(mask.to_vec());
    }
    let src = GrayImage::from_raw(src_size, src_size, mask.to_vec()).ok_or_else(|| {
        BgError::BadBuffer {
            width: src_size,
            height: src_size,
            expected: src_size as usize * src_size as usize,
            got: mask.len(),
        }
    })?;
    Ok(image::imageops::resize(&src, dst_w, dst_h, FilterType::Triangle).into_raw())
}

fn box_blur_f32(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let mut tmp = vec![0.0_f32; w * h];
    let mut out = vec![0.0_f32; w * h];

    for y in 0..h {
        let row = y * w;
        let mut sum = 0.0_f32;
        let mut count = 0.0_f32;
        let init_end = radius.min(w - 1);
        for x in 0..=init_end {
            sum += src[row + x];
            count += 1.0;
        }
        tmp[row] = sum / count;
        for x in 1..w {
            if let Some(add_x) = x.checked_add(radius).filter(|&a| a < w) {
                sum += src[row + add_x];
                count += 1.0;
            }
            if let Some(sub_x) = x.checked_sub(radius + 1) {
                sum -= src[row + sub_x];
                count -= 1.0;
            }
            tmp[row + x] = sum / count;
        }
    }

    for x in 0..w {
        let mut sum = 0.0_f32;
        let mut count = 0.0_f32;
        let init_end = radius.min(h - 1);
        for y in 0..=init_end {
            sum += tmp[y * w + x];
            count += 1.0;
        }
        out[x] = sum / count;
        for y in 1..h {
            if let Some(add_y) = y.checked_add(radius).filter(|&a| a < h) {
                sum += tmp[add_y * w + x];
                count += 1.0;
            }
            if let Some(sub_y) = y.checked_sub(radius + 1) {
                sum -= tmp[sub_y * w + x];
                count -= 1.0;
            }
            out[y * w + x] = sum / count;
        }
    }

    out
}

#[allow(clippy::similar_names, clippy::many_single_char_names)]
pub fn guided_filter(
    guide: &[f32],
    src: &[f32],
    w: usize,
    h: usize,
    radius: usize,
    eps: f32,
) -> Vec<f32> {
    let n = w * h;
    let mean_i = box_blur_f32(guide, w, h, radius);
    let mean_p = box_blur_f32(src, w, h, radius);

    let mut ip = vec![0.0_f32; n];
    let mut ii = vec![0.0_f32; n];
    for i in 0..n {
        ip[i] = guide[i] * src[i];
        ii[i] = guide[i] * guide[i];
    }

    let corr_ip = box_blur_f32(&ip, w, h, radius);
    let corr_ii = box_blur_f32(&ii, w, h, radius);

    let mut a = vec![0.0_f32; n];
    let mut b = vec![0.0_f32; n];
    for i in 0..n {
        let cov_ip = corr_ip[i] - mean_i[i] * mean_p[i];
        let var_i = (corr_ii[i] - mean_i[i] * mean_i[i]).max(0.0);
        let ai = cov_ip / (var_i + eps);
        a[i] = ai;
        b[i] = mean_p[i] - ai * mean_i[i];
    }

    let mean_a = box_blur_f32(&a, w, h, radius);
    let mean_b = box_blur_f32(&b, w, h, radius);

    let mut q = vec![0.0_f32; n];
    for i in 0..n {
        q[i] = (mean_a[i] * guide[i] + mean_b[i]).clamp(0.0, 1.0);
    }
    q
}

pub fn apply_threshold_and_feather(
    mask: &[f32],
    w: usize,
    h: usize,
    threshold: f32,
    feather: f32,
) -> Vec<f32> {
    let t = threshold.clamp(0.01, 0.99);
    let mut out = if (t - 0.5).abs() > 0.005 {
        let half_band = 0.12_f32;
        let lo = (t - half_band).max(0.0);
        let hi = (t + half_band).min(1.0);
        let span = (hi - lo).max(1e-4);
        mask.iter()
            .map(|&v| {
                let x = ((v - lo) / span).clamp(0.0, 1.0);
                x * x * (3.0 - 2.0 * x)
            })
            .collect::<Vec<f32>>()
    } else {
        mask.to_vec()
    };

    if feather >= 0.5 {
        let r = feather.round().clamp(1.0, 64.0) as usize;
        out = box_blur_f32(&out, w, h, r);
        out = box_blur_f32(&out, w, h, r);
    }
    out
}

pub fn decontaminate_edges(rgba: &mut [u8], alpha: &[f32], w: usize, h: usize) {
    let n = w * h;
    let mut fg_r = vec![0.0_f32; n];
    let mut fg_g = vec![0.0_f32; n];
    let mut fg_b = vec![0.0_f32; n];
    let mut fg_w = vec![0.0_f32; n];

    for (i, px) in rgba.as_chunks::<4>().0.iter().enumerate() {
        let a = alpha[i];
        if a > 0.85 {
            fg_r[i] = f32::from(px[0]) * a;
            fg_g[i] = f32::from(px[1]) * a;
            fg_b[i] = f32::from(px[2]) * a;
            fg_w[i] = a;
        }
    }

    let radius = 4usize;
    let sum_r = box_blur_f32(&fg_r, w, h, radius);
    let sum_g = box_blur_f32(&fg_g, w, h, radius);
    let sum_b = box_blur_f32(&fg_b, w, h, radius);
    let sum_w = box_blur_f32(&fg_w, w, h, radius);

    for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let a = alpha[i];
        if a > 0.02 && a < 0.90 && sum_w[i] > 0.01 {
            let est_r = sum_r[i] / sum_w[i];
            let est_g = sum_g[i] / sum_w[i];
            let est_b = sum_b[i] / sum_w[i];
            let mix = (1.0 - a).clamp(0.0, 0.75);
            px[0] = (f32::from(px[0]) * (1.0 - mix) + est_r * mix)
                .round()
                .clamp(0.0, 255.0) as u8;
            px[1] = (f32::from(px[1]) * (1.0 - mix) + est_g * mix)
                .round()
                .clamp(0.0, 255.0) as u8;
            px[2] = (f32::from(px[2]) * (1.0 - mix) + est_b * mix)
                .round()
                .clamp(0.0, 255.0) as u8;
        }
    }
}

pub fn apply_mask_refined(
    original: &RgbaImage,
    mask_at_model_size: &[u8],
    model_size: u32,
    params: PostprocessParams,
) -> Result<(RgbaImage, Vec<u8>)> {
    let w = original.width();
    let h = original.height();
    let wu = w as usize;
    let hu = h as usize;

    let upscaled = upscale_mask(mask_at_model_size, model_size, w, h)?;
    let mut alpha_f32: Vec<f32> = upscaled.iter().map(|&v| f32::from(v) / 255.0).collect();

    if params.refine_edges {
        let guide: Vec<f32> = original
            .as_raw()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                (0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2]))
                    / 255.0
            })
            .collect();
        let radius = ((w.max(h) / 512).clamp(2, 8)) as usize;
        alpha_f32 = guided_filter(&guide, &alpha_f32, wu, hu, radius, 1e-3);
    }

    alpha_f32 = apply_threshold_and_feather(&alpha_f32, wu, hu, params.threshold, params.feather);

    let mut out_pixels = original.as_raw().clone();
    if params.decontaminate {
        decontaminate_edges(&mut out_pixels, &alpha_f32, wu, hu);
    }

    let mut final_mask = vec![0_u8; wu * hu];
    for (i, px) in out_pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let m = (alpha_f32[i] * 255.0).round().clamp(0.0, 255.0) as u8;
        final_mask[i] = m;
        px[3] = ((u16::from(px[3]) * u16::from(m) + 127) / 255) as u8;
    }

    let out_image = RgbaImage::from_raw(w, h, out_pixels).ok_or_else(|| BgError::BadBuffer {
        width: w,
        height: h,
        expected: wu * hu * 4,
        got: 0,
    })?;
    Ok((out_image, final_mask))
}

pub fn encode_rgba_png(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    image
        .write_to(&mut buf, ImageFormat::Png)
        .map_err(|e| BgError::Encode(e.to_string()))?;
    Ok(buf.into_inner())
}

pub fn encode_mask_png(width: u32, height: u32, mask: &[u8]) -> Result<Vec<u8>> {
    let img = GrayImage::from_raw(width, height, mask.to_vec())
        .ok_or_else(|| BgError::Encode("invalid mask buffer".into()))?;
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png)
        .map_err(|e| BgError::Encode(e.to_string()))?;
    Ok(buf.into_inner())
}
