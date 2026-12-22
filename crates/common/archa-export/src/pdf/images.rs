//! Image loading, downsampling, compression, and SHA-256 deduplication for PDF export.
//! Mirrors Electron 1.20.0's image plan (`packages/legacy/protocol/src/pdf-export.ts`):
//!  - crop to the visible box region for `cover` / `contain` / `fill` (never stretches aspect ratio)
//!  - downsample only when cropped source exceeds target by more than `downsample_above` %
//!  - `auto`: photos -> JPEG (`DCTDecode`), flat graphics -> FlateDecode; transparent photos -> JPEG + SMask
//!  - `jpeg`: JPEG (+ SMask when alpha); `lossless`: FlateDecode (+ SMask when alpha)
//!  - full SHA-256 cache for decoded sources (1 decode per unique image) and encoded XObjects
//!  - strict errors on missing/unsupported/corrupt images (no silent skip, no retry/fallback).

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

use base64::Engine as _;
use image::imageops::FilterType;
use image::{ColorType, DynamicImage, GenericImageView, ImageReader, Limits};
use jpeg_encoder::{ColorType as JpegColorType, Encoder as JpegEncoder, SamplingFactor};
use sha2::{Digest, Sha256};

use crate::pdf::shadow::{ShadowShape, render_soft_shadow, shadow_cache_key, shadow_metrics};
use crate::pdf::writer::{PdfImage, deflate_level9};
use crate::pipeline::AssetResolver;
use crate::{ExportError, ExportJob, ExportQuality, ImageFormatMode, Result};

const MAX_IMAGE_DIM: u32 = 16_384;
const MAX_IMAGE_ALLOC_BYTES: u64 = 128 * 1024 * 1024;
/// Default total byte budget for keeping decoded images alive in memory during one export run.
pub const DEFAULT_DECODE_CACHE_BUDGET_BYTES: usize = 128 * 1024 * 1024;

/// How an image fits inside its box (matches Electron `ImageFit` / `PaintFit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitMode {
    Cover,
    Contain,
    Fill,
}

/// Output placement of an embedded image relative to its CSS box (0..w, 0..h).
#[derive(Clone, Copy, Debug)]
pub struct ImagePlacement {
    /// Local offset within the node box in CSS px.
    pub dx: f64,
    pub dy: f64,
    /// Rendered width and height in CSS px.
    pub dw: f64,
    pub dh: f64,
}

/// Planned source crop, encoded pixel size, and destination rectangle in CSS px.
#[derive(Clone, Copy, Debug)]
pub struct ImagePlan {
    pub crop_x: u32,
    pub crop_y: u32,
    pub crop_w: u32,
    pub crop_h: u32,
    pub out_w: u32,
    pub out_h: u32,
    pub dest: ImagePlacement,
}

pub struct EmbeddedImage {
    pub name: String,
    pub dest: ImagePlacement,
}

struct CachedDecoded {
    image: Arc<DynamicImage>,
    bytes: usize,
}

pub struct ImageCache {
    /// Full SHA-256 hex -> decoded image (bounded by `decoded_budget`, LRU evicted).
    decoded: HashMap<String, CachedDecoded>,
    /// Least-recently-used at front, most-recently-used at back.
    lru: VecDeque<String>,
    decoded_bytes: usize,
    decoded_budget: usize,
    /// Deduplication key -> index in `images`.
    index: HashMap<String, usize>,
    /// Variant group key `(hash, crop, format, quality, grayscale)` -> indices in `images`.
    variants: HashMap<String, Vec<usize>>,
    pub images: Vec<PdfImage>,
}

impl ImageCache {
    pub fn new() -> Self {
        Self::with_budget(DEFAULT_DECODE_CACHE_BUDGET_BYTES)
    }

    pub fn with_budget(decoded_budget: usize) -> Self {
        Self {
            decoded: HashMap::new(),
            lru: VecDeque::new(),
            decoded_bytes: 0,
            decoded_budget,
            index: HashMap::new(),
            variants: HashMap::new(),
            images: Vec::new(),
        }
    }

    /// Current total decoded bytes retained in cache.
    #[cfg(test)]
    pub fn decoded_bytes(&self) -> usize {
        self.decoded_bytes
    }

    /// Number of decoded images currently retained in cache.
    #[cfg(test)]
    pub fn decoded_len(&self) -> usize {
        self.decoded.len()
    }

    fn touch_lru(&mut self, hash: &str) {
        if let Some(pos) = self.lru.iter().position(|k| k == hash) {
            self.lru.remove(pos);
        }
        self.lru.push_back(hash.to_owned());
    }

    fn insert_decoded(&mut self, hash: &str, image: Arc<DynamicImage>) {
        let entry_bytes = image.as_bytes().len();
        if self.decoded_budget == 0 || entry_bytes > self.decoded_budget {
            return;
        }
        while self.decoded_bytes.saturating_add(entry_bytes) > self.decoded_budget {
            let Some(oldest) = self.lru.pop_front() else {
                break;
            };
            if let Some(removed) = self.decoded.remove(&oldest) {
                self.decoded_bytes = self.decoded_bytes.saturating_sub(removed.bytes);
            }
        }
        if let Some(prev) = self.decoded.insert(
            hash.to_owned(),
            CachedDecoded {
                image,
                bytes: entry_bytes,
            },
        ) {
            self.decoded_bytes = self.decoded_bytes.saturating_sub(prev.bytes);
        }
        self.decoded_bytes = self.decoded_bytes.saturating_add(entry_bytes);
        self.touch_lru(hash);
    }

    /// Renders (or reuses a cached) Gaussian-blurred soft drop shadow Image XObject + SMask.
    /// Returns `(xobject_name, pad_css)`.
    #[allow(clippy::too_many_arguments)]
    pub fn embed_soft_shadow(
        &mut self,
        shape: ShadowShape,
        blur: f64,
        rgb: [f64; 3],
        alpha: f64,
        grayscale: bool,
        effect_dpi: u32,
    ) -> (String, f64) {
        let key = shadow_cache_key(shape, blur, rgb, alpha, grayscale, effect_dpi);
        let (pad_css, _, _, _) = match shape {
            ShadowShape::RoundedRect { w, h, .. } | ShadowShape::Ellipse { w, h } => {
                shadow_metrics(w, h, blur, effect_dpi)
            }
        };
        if let Some(&idx) = self.index.get(&key) {
            return (self.images[idx].name.clone(), pad_css);
        }
        let name = format!("Im{}", self.images.len());
        let sh = render_soft_shadow(name.clone(), shape, blur, rgb, alpha, grayscale, effect_dpi);
        let idx = self.images.len();
        self.images.push(sh.image);
        self.index.insert(sh.cache_key, idx);
        (name, sh.pad_css)
    }

    /// Loads, plans (`cover`/`contain`/`fill`), crops, downsamples (if above threshold), compresses,
    /// and deduplicates `src` for a CSS box `box_w x box_h`.
    #[allow(clippy::too_many_arguments)]
    pub fn embed(
        &mut self,
        src: &str,
        box_w: f64,
        box_h: f64,
        fit: FitMode,
        quality: &ExportQuality,
        asset_dir: Option<&Path>,
        asset_resolver: Option<AssetResolver<'_>>,
        job: &ExportJob,
    ) -> Result<EmbeddedImage> {
        job.check()?;
        let raw_bytes = load_bytes(src, asset_dir, asset_resolver)?;
        let hash = sha256_hex(&raw_bytes);

        let img = if let Some(cached) = self.decoded.get(&hash) {
            let arc = Arc::clone(&cached.image);
            self.touch_lru(&hash);
            arc
        } else {
            let decoded = decode_with_limits(src, &raw_bytes)?;
            let arc = Arc::new(decoded);
            self.insert_decoded(&hash, Arc::clone(&arc));
            arc
        };

        let (nat_w, nat_h) = img.dimensions();
        if nat_w == 0 || nat_h == 0 {
            return Err(ExportError::ImageLoad {
                src: short_src(src),
                reason: "image has zero dimensions".to_owned(),
            });
        }

        let plan = plan_image(box_w, box_h, nat_w, nat_h, fit, quality);
        let group_key = format!(
            "{hash}|c{},{},{}x{}|m{:?}|q{}|g{}",
            plan.crop_x,
            plan.crop_y,
            plan.crop_w,
            plan.crop_h,
            quality.image_format,
            quality.jpeg_quality,
            u8::from(quality.grayscale)
        );
        let key = format!("{group_key}|o{}x{}", plan.out_w, plan.out_h);
        if let Some(&idx) = self.index.get(&key) {
            return Ok(EmbeddedImage {
                name: self.images[idx].name.clone(),
                dest: plan.dest,
            });
        }
        // If an identical crop with identical encoding settings was already embedded at equal or
        // higher resolution, reuse that XObject (PDF scales it cleanly on draw) instead of
        // duplicating bytes for a smaller thumbnail.
        if let Some(existing) = self.variants.get(&group_key)
            && let Some(&best_idx) = existing
                .iter()
                .filter(|&&i| {
                    self.images[i].width >= plan.out_w && self.images[i].height >= plan.out_h
                })
                .min_by_key(|&&i| {
                    u64::from(self.images[i].width) * u64::from(self.images[i].height)
                })
        {
            return Ok(EmbeddedImage {
                name: self.images[best_idx].name.clone(),
                dest: plan.dest,
            });
        }

        job.check()?;
        let needs_crop =
            plan.crop_x > 0 || plan.crop_y > 0 || plan.crop_w != nat_w || plan.crop_h != nat_h;
        let needs_resize = plan.out_w != plan.crop_w || plan.out_h != plan.crop_h;

        let owned;
        let target: &DynamicImage = if needs_crop && needs_resize {
            let cropped = img.crop_imm(plan.crop_x, plan.crop_y, plan.crop_w, plan.crop_h);
            owned = cropped.resize_exact(plan.out_w, plan.out_h, FilterType::Lanczos3);
            &owned
        } else if needs_crop {
            owned = img.crop_imm(plan.crop_x, plan.crop_y, plan.crop_w, plan.crop_h);
            &owned
        } else if needs_resize {
            owned = img.resize_exact(plan.out_w, plan.out_h, FilterType::Lanczos3);
            &owned
        } else {
            &img
        };

        let name = format!("Im{}", self.images.len());
        let pdf_img = encode_pdf_image(name.clone(), src, target, quality)?;
        let idx = self.images.len();
        self.images.push(pdf_img);
        self.index.insert(key, idx);
        self.variants.entry(group_key).or_default().push(idx);
        Ok(EmbeddedImage {
            name,
            dest: plan.dest,
        })
    }
}

/// Port of Electron's `drawnRect` + `planImage` (`packages/legacy/protocol/src/pdf-export.ts`).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn plan_image(
    box_w: f64,
    box_h: f64,
    nat_w: u32,
    nat_h: u32,
    fit: FitMode,
    quality: &ExportQuality,
) -> ImagePlan {
    let bw = box_w.max(1.0);
    let bh = box_h.max(1.0);
    let nw = f64::from(nat_w);
    let nh = f64::from(nat_h);

    let (dx, dy, dw, dh) = match fit {
        FitMode::Fill => (0.0, 0.0, bw, bh),
        FitMode::Cover => {
            let k = (bw / nw).max(bh / nh);
            let w = nw * k;
            let h = nh * k;
            ((bw - w) * 0.5, (bh - h) * 0.5, w, h)
        }
        FitMode::Contain => {
            let k = (bw / nw).min(bh / nh);
            let w = nw * k;
            let h = nh * k;
            ((bw - w) * 0.5, (bh - h) * 0.5, w, h)
        }
    };

    // Intersect drawn rect with box rect [0, bw] x [0, bh].
    let seen_x = dx.max(0.0);
    let seen_y = dy.max(0.0);
    let seen_right = (dx + dw).min(bw);
    let seen_bottom = (dy + dh).min(bh);
    let seen_w = (seen_right - seen_x).max(0.01);
    let seen_h = (seen_bottom - seen_y).max(0.01);

    let sx = nw / dw.max(1e-6);
    let sy = nh / dh.max(1e-6);
    let crop_x = ((seen_x - dx) * sx).floor().clamp(0.0, nw - 1.0) as u32;
    let crop_y = ((seen_y - dy) * sy).floor().clamp(0.0, nh - 1.0) as u32;
    let crop_w = ((seen_w * sx).round().max(1.0) as u32)
        .min(nat_w.saturating_sub(crop_x))
        .max(1);
    let crop_h = ((seen_h * sy).round().max(1.0) as u32)
        .min(nat_h.saturating_sub(crop_y))
        .max(1);

    let want_w = (seen_w / 96.0) * f64::from(quality.dpi);
    let want_h = (seen_h / 96.0) * f64::from(quality.dpi);
    let threshold = 1.0 + f64::from(quality.downsample_above) / 100.0;
    let should_resize =
        f64::from(crop_w) > want_w * threshold || f64::from(crop_h) > want_h * threshold;

    let (out_w, out_h) = if should_resize {
        (
            want_w.min(f64::from(crop_w)).round().max(1.0) as u32,
            want_h.min(f64::from(crop_h)).round().max(1.0) as u32,
        )
    } else {
        (crop_w, crop_h)
    };

    ImagePlan {
        crop_x,
        crop_y,
        crop_w,
        crop_h,
        out_w,
        out_h,
        dest: ImagePlacement {
            dx: seen_x,
            dy: seen_y,
            dw: seen_w,
            dh: seen_h,
        },
    }
}

fn decode_with_limits(src: &str, raw_bytes: &[u8]) -> Result<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(raw_bytes))
        .with_guessed_format()
        .map_err(|e| ExportError::ImageLoad {
            src: short_src(src),
            reason: e.to_string(),
        })?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIM);
    limits.max_image_height = Some(MAX_IMAGE_DIM);
    limits.max_alloc = Some(MAX_IMAGE_ALLOC_BYTES);
    reader.limits(limits);
    reader.decode().map_err(|e| ExportError::ImageLoad {
        src: short_src(src),
        reason: e.to_string(),
    })
}

/// Checks for any pixel with alpha < 255 without copying the image buffer.
fn has_transparency(img: &DynamicImage) -> bool {
    if let Some(rgba) = img.as_rgba8() {
        return rgba.pixels().any(|p| p[3] < 255);
    }
    if let Some(la) = img.as_luma_alpha8() {
        return la.pixels().any(|p| p[1] < 255);
    }
    if let Some(rgba16) = img.as_rgba16() {
        return rgba16.pixels().any(|p| p[3] < u16::MAX);
    }
    if let Some(la16) = img.as_luma_alpha16() {
        return la16.pixels().any(|p| p[1] < u16::MAX);
    }
    false
}

/// Estimates distinct-color ratio on a small stride sample (matches Electron's `colorRatio >= 0.25`).
#[allow(clippy::many_single_char_names, clippy::cast_precision_loss)]
fn is_photographic(img: &DynamicImage) -> bool {
    let (w, h) = img.dimensions();
    let total = u64::from(w) * u64::from(h);
    if total == 0 {
        return false;
    }
    let step = ((total / 4096).max(1) as f64).sqrt().ceil().max(1.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let stride = step as u32;
    let mut seen = HashSet::<[u8; 3]>::new();
    let mut sampled = 0usize;
    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            let p = img.get_pixel(x, y);
            seen.insert([p[0] >> 2, p[1] >> 2, p[2] >> 2]);
            sampled += 1;
            x += stride;
        }
        y += stride;
    }
    if sampled == 0 {
        return false;
    }
    #[allow(clippy::cast_precision_loss)]
    let ratio = seen.len() as f64 / sampled as f64;
    ratio >= 0.25
}

#[allow(clippy::too_many_lines)]
fn encode_pdf_image(
    name: String,
    src: &str,
    img: &DynamicImage,
    quality: &ExportQuality,
) -> Result<PdfImage> {
    // In `Auto` mode, guard against limited-palette textured illustrations that pass
    // `!is_photographic` yet compress poorly under FlateDecode (e.g. 9x larger than JPEG).
    const AUTO_FLATE_COMPARE_THRESHOLD: usize = 8 * 1024;
    let (width, height) = img.dimensions();
    let has_alpha = has_transparency(img);
    let is_auto = quality.image_format == ImageFormatMode::Auto;
    let use_lossless = match quality.image_format {
        ImageFormatMode::Lossless => true,
        ImageFormatMode::Jpeg => false,
        ImageFormatMode::Auto => !is_photographic(img),
    };
    let prefer_jpeg_over_flate = |flate_len: usize, jpeg_len: usize| -> bool {
        jpeg_len.saturating_mul(4) < flate_len.saturating_mul(3)
    };

    if has_alpha {
        let rgba = img.to_rgba8();
        let mut alpha = Vec::with_capacity((width * height) as usize);
        if use_lossless {
            if quality.grayscale {
                let mut gray = Vec::with_capacity((width * height) as usize);
                for p in rgba.pixels() {
                    gray.push(rgb_to_luma(p[0], p[1], p[2]));
                    alpha.push(p[3]);
                }
                let flate = deflate_level9(&gray);
                let smask = Some(deflate_level9(&alpha));
                if is_auto && flate.len() > AUTO_FLATE_COMPARE_THRESHOLD {
                    let jpeg = encode_jpeg(
                        src,
                        &gray,
                        width,
                        height,
                        ColorType::L8,
                        quality.jpeg_quality,
                    )?;
                    if prefer_jpeg_over_flate(flate.len(), jpeg.len()) {
                        return Ok(PdfImage {
                            name,
                            width,
                            height,
                            color_space: "/DeviceGray",
                            filter: "/DCTDecode",
                            data: jpeg,
                            smask,
                            smask_dims: None,
                        });
                    }
                }
                return Ok(PdfImage {
                    name,
                    width,
                    height,
                    color_space: "/DeviceGray",
                    filter: "/FlateDecode",
                    data: flate,
                    smask,
                    smask_dims: None,
                });
            }
            let mut rgb = Vec::with_capacity((width * height * 3) as usize);
            for p in rgba.pixels() {
                rgb.extend_from_slice(&[p[0], p[1], p[2]]);
                alpha.push(p[3]);
            }
            let flate = deflate_level9(&rgb);
            let smask = Some(deflate_level9(&alpha));
            if is_auto && flate.len() > AUTO_FLATE_COMPARE_THRESHOLD {
                let jpeg = encode_jpeg(
                    src,
                    &rgb,
                    width,
                    height,
                    ColorType::Rgb8,
                    quality.jpeg_quality,
                )?;
                if prefer_jpeg_over_flate(flate.len(), jpeg.len()) {
                    return Ok(PdfImage {
                        name,
                        width,
                        height,
                        color_space: "/DeviceRGB",
                        filter: "/DCTDecode",
                        data: jpeg,
                        smask,
                        smask_dims: None,
                    });
                }
            }
            return Ok(PdfImage {
                name,
                width,
                height,
                color_space: "/DeviceRGB",
                filter: "/FlateDecode",
                data: flate,
                smask,
                smask_dims: None,
            });
        }
        // Electron's `jpeg-masked`: JPEG color plane + FlateDecode alpha SMask.
        if quality.grayscale {
            let mut gray = Vec::with_capacity((width * height) as usize);
            for p in rgba.pixels() {
                gray.push(rgb_to_luma(p[0], p[1], p[2]));
                alpha.push(p[3]);
            }
            let jpeg = encode_jpeg(
                src,
                &gray,
                width,
                height,
                ColorType::L8,
                quality.jpeg_quality,
            )?;
            return Ok(PdfImage {
                name,
                width,
                height,
                color_space: "/DeviceGray",
                filter: "/DCTDecode",
                data: jpeg,
                smask: Some(deflate_level9(&alpha)),
                smask_dims: None,
            });
        }
        let mut rgb = Vec::with_capacity((width * height * 3) as usize);
        for p in rgba.pixels() {
            rgb.extend_from_slice(&[p[0], p[1], p[2]]);
            alpha.push(p[3]);
        }
        let jpeg = encode_jpeg(
            src,
            &rgb,
            width,
            height,
            ColorType::Rgb8,
            quality.jpeg_quality,
        )?;
        return Ok(PdfImage {
            name,
            width,
            height,
            color_space: "/DeviceRGB",
            filter: "/DCTDecode",
            data: jpeg,
            smask: Some(deflate_level9(&alpha)),
            smask_dims: None,
        });
    }

    if use_lossless {
        if quality.grayscale {
            let gray = img.to_luma8();
            let flate = deflate_level9(gray.as_raw());
            if is_auto && flate.len() > AUTO_FLATE_COMPARE_THRESHOLD {
                let jpeg = encode_jpeg(
                    src,
                    gray.as_raw(),
                    width,
                    height,
                    ColorType::L8,
                    quality.jpeg_quality,
                )?;
                if prefer_jpeg_over_flate(flate.len(), jpeg.len()) {
                    return Ok(PdfImage {
                        name,
                        width,
                        height,
                        color_space: "/DeviceGray",
                        filter: "/DCTDecode",
                        data: jpeg,
                        smask: None,
                        smask_dims: None,
                    });
                }
            }
            return Ok(PdfImage {
                name,
                width,
                height,
                color_space: "/DeviceGray",
                filter: "/FlateDecode",
                data: flate,
                smask: None,
                smask_dims: None,
            });
        }
        let rgb = img.to_rgb8();
        let flate = deflate_level9(rgb.as_raw());
        if is_auto && flate.len() > AUTO_FLATE_COMPARE_THRESHOLD {
            let jpeg = encode_jpeg(
                src,
                rgb.as_raw(),
                width,
                height,
                ColorType::Rgb8,
                quality.jpeg_quality,
            )?;
            if prefer_jpeg_over_flate(flate.len(), jpeg.len()) {
                return Ok(PdfImage {
                    name,
                    width,
                    height,
                    color_space: "/DeviceRGB",
                    filter: "/DCTDecode",
                    data: jpeg,
                    smask: None,
                    smask_dims: None,
                });
            }
        }
        return Ok(PdfImage {
            name,
            width,
            height,
            color_space: "/DeviceRGB",
            filter: "/FlateDecode",
            data: flate,
            smask: None,
            smask_dims: None,
        });
    }

    if quality.grayscale {
        let gray = img.to_luma8();
        let jpeg = encode_jpeg(
            src,
            gray.as_raw(),
            width,
            height,
            ColorType::L8,
            quality.jpeg_quality,
        )?;
        Ok(PdfImage {
            name,
            width,
            height,
            color_space: "/DeviceGray",
            filter: "/DCTDecode",
            data: jpeg,
            smask: None,
            smask_dims: None,
        })
    } else {
        let rgb = img.to_rgb8();
        let jpeg = encode_jpeg(
            src,
            rgb.as_raw(),
            width,
            height,
            ColorType::Rgb8,
            quality.jpeg_quality,
        )?;
        Ok(PdfImage {
            name,
            width,
            height,
            color_space: "/DeviceRGB",
            filter: "/DCTDecode",
            data: jpeg,
            smask: None,
            smask_dims: None,
        })
    }
}

fn encode_jpeg(
    src: &str,
    raw: &[u8],
    width: u32,
    height: u32,
    color_type: ColorType,
    jpeg_quality: u8,
) -> Result<Vec<u8>> {
    let w = u16::try_from(width)
        .map_err(|_| ExportError::Encode(format!("JPEG width overflow for {}", short_src(src))))?;
    let h = u16::try_from(height)
        .map_err(|_| ExportError::Encode(format!("JPEG height overflow for {}", short_src(src))))?;
    let mut buf = Vec::new();
    let mut enc = JpegEncoder::new(&mut buf, jpeg_quality.clamp(1, 100));
    enc.set_optimized_huffman_tables(true);
    let jpeg_color = match color_type {
        ColorType::L8 => JpegColorType::Luma,
        ColorType::Rgb8 => {
            enc.set_sampling_factor(SamplingFactor::R_4_2_0);
            JpegColorType::Rgb
        }
        other => {
            return Err(ExportError::Encode(format!(
                "unsupported JPEG color type {other:?} for {}",
                short_src(src)
            )));
        }
    };
    enc.encode(raw, w, h, jpeg_color)
        .map_err(|e| ExportError::Encode(format!("JPEG for {}: {e}", short_src(src))))?;
    Ok(buf)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn rgb_to_luma(r: u8, g: u8, b: u8) -> u8 {
    (0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b))
        .round()
        .clamp(0.0, 255.0) as u8
}

fn load_bytes(
    src: &str,
    asset_dir: Option<&Path>,
    asset_resolver: Option<AssetResolver<'_>>,
) -> Result<Vec<u8>> {
    if let Some(rest) = src.strip_prefix("data:") {
        let (_, b64) = rest
            .split_once(";base64,")
            .ok_or_else(|| ExportError::ImageLoad {
                src: short_src(src),
                reason: "only base64 data URLs are supported".to_owned(),
            })?;
        return base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .map_err(|e| ExportError::ImageLoad {
                src: short_src(src),
                reason: format!("invalid base64: {e}"),
            });
    }
    if let Some(rel) = src.strip_prefix("asset:") {
        if let Some(resolver) = asset_resolver {
            return resolver(src).map_err(|reason| ExportError::ImageLoad {
                src: short_src(src),
                reason,
            });
        }
        let dir = asset_dir.ok_or_else(|| ExportError::ImageLoad {
            src: short_src(src),
            reason: "no asset directory configured for this document".to_owned(),
        })?;
        let parts: Vec<&str> = rel.trim_start_matches(['/', '\\']).split('/').collect();
        let plain = !parts.is_empty()
            && parts
                .iter()
                .all(|p| !p.is_empty() && *p != "." && *p != ".." && !p.contains(['\\', ':']));
        if !plain {
            return Err(ExportError::ImageLoad {
                src: short_src(src),
                reason: "invalid asset path".to_owned(),
            });
        }
        let candidate = parts.iter().fold(dir.to_path_buf(), |p, part| p.join(part));
        return std::fs::read(&candidate).map_err(|e| ExportError::ImageLoad {
            src: short_src(src),
            reason: format!("{}: {e}", candidate.display()),
        });
    }
    if let Some(path) = src.strip_prefix("file://") {
        let clean = path.trim_start_matches('/');
        let p = if cfg!(windows) {
            clean.replace('/', "\\")
        } else {
            format!("/{clean}")
        };
        return std::fs::read(&p).map_err(|e| ExportError::ImageLoad {
            src: short_src(src),
            reason: e.to_string(),
        });
    }
    if Path::new(src).is_absolute() {
        return std::fs::read(src).map_err(|e| ExportError::ImageLoad {
            src: short_src(src),
            reason: e.to_string(),
        });
    }
    if src.starts_with("http://") || src.starts_with("https://") {
        return Err(ExportError::ImageLoad {
            src: short_src(src),
            reason: "remote HTTP(S) images cannot be embedded during offline PDF export".to_owned(),
        });
    }
    Err(ExportError::ImageLoad {
        src: short_src(src),
        reason: "unsupported image URI scheme".to_owned(),
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in &digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

pub fn short_src(src: &str) -> String {
    let mut chars = src.char_indices();
    let Some((cut_idx, _)) = chars.nth(77) else {
        return src.to_owned();
    };
    if chars.nth(2).is_some() {
        format!("{}...", &src[..cut_idx])
    } else {
        src.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    #[test]
    fn short_src_truncates_utf8_on_char_boundaries_without_panic() {
        // Each emoji/CJK char is multi-byte; byte index 77 falls mid-character.
        let cjk = "日本語のとても長いファイル名".repeat(8);
        let out = short_src(&cjk);
        assert!(out.ends_with("..."));
        assert_eq!(out.chars().count(), 80);

        let emoji = "😀".repeat(85);
        let out_emoji = short_src(&emoji);
        assert!(out_emoji.ends_with("..."));
        assert_eq!(out_emoji.chars().count(), 80);

        let exact_80 = "é".repeat(80);
        assert_eq!(short_src(&exact_80), exact_80);
    }

    #[test]
    fn decode_cache_evicts_lru_entries_when_budget_exceeded() {
        // 10x10 RGB = 300 bytes per decoded image; budget fits exactly 2 images.
        let mut cache = ImageCache::with_budget(600);
        let make_img = |r: u8| {
            let img = RgbImage::from_pixel(10, 10, Rgb([r, 0, 0]));
            Arc::new(DynamicImage::ImageRgb8(img))
        };

        cache.insert_decoded("a", make_img(1));
        cache.insert_decoded("b", make_img(2));
        assert_eq!(cache.decoded_len(), 2);
        assert_eq!(cache.decoded_bytes(), 600);

        // Touch 'a' so 'b' becomes least-recently-used.
        cache.touch_lru("a");
        cache.insert_decoded("c", make_img(3));
        assert_eq!(cache.decoded_len(), 2);
        assert_eq!(cache.decoded_bytes(), 600);
        assert!(cache.decoded.contains_key("a"));
        assert!(!cache.decoded.contains_key("b"));
        assert!(cache.decoded.contains_key("c"));

        // Single image bigger than budget is not cached at all.
        let huge = Arc::new(DynamicImage::ImageRgb8(RgbImage::new(20, 20)));
        cache.insert_decoded("huge", huge);
        assert!(!cache.decoded.contains_key("huge"));
        assert_eq!(cache.decoded_bytes(), 600);
    }
}
