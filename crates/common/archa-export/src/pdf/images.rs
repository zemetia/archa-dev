//! Image loading, downsampling, compression, and SHA-256 deduplication for PDF export.
//! Mirrors Electron 1.20.0's image plan (`packages/protocol/src/pdf-export.ts`):
//!  - target pixel size derived from CSS box size * (dpi / 96)
//!  - downsample only when source exceeds target by more than `downsample_above` %
//!  - opaque photos -> JPEG (`DCTDecode`), alpha images -> FlateDecode RGB/Gray + SMask
//!  - identical source hash + target size embedded once across all pages.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;

use base64::Engine as _;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{ColorType, DynamicImage, GenericImageView};
use sha2::{Digest, Sha256};

use crate::ExportQuality;
use crate::pdf::writer::{PdfImage, deflate_level9};

pub struct ImageCache {
    /// Deduplication key -> index in `images`.
    index: HashMap<String, usize>,
    pub images: Vec<PdfImage>,
}

impl ImageCache {
    pub fn new() -> Self {
        Self {
            index: HashMap::new(),
            images: Vec::new(),
        }
    }

    /// Loads, resizes (if above threshold), compresses, and deduplicates `src` for a CSS box `box_w x box_h`.
    /// Returns the PDF XObject name (`Im0`, `Im1`, ...) if successful.
    pub fn embed(
        &mut self,
        src: &str,
        box_w: f64,
        box_h: f64,
        quality: &ExportQuality,
        asset_dir: Option<&Path>,
    ) -> Option<String> {
        let raw_bytes = load_bytes(src, asset_dir)?;
        let hash = sha256_hex(&raw_bytes);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let target_w = ((box_w.max(1.0) * f64::from(quality.dpi)) / 96.0).round() as u32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let target_h = ((box_h.max(1.0) * f64::from(quality.dpi)) / 96.0).round() as u32;

        // Decode header/image to compute exact plan.
        let img = image::load_from_memory(&raw_bytes).ok()?;
        let (nat_w, nat_h) = img.dimensions();
        if nat_w == 0 || nat_h == 0 {
            return None;
        }

        // Only downsample when natural dimensions exceed target by more than `downsample_above` %.
        let threshold = 1.0 + f64::from(quality.downsample_above) / 100.0;
        let scale_w = f64::from(target_w) / f64::from(nat_w);
        let scale_h = f64::from(target_h) / f64::from(nat_h);
        let scale = scale_w.max(scale_h).min(1.0);
        let should_resize = f64::from(nat_w) > f64::from(target_w) * threshold
            || f64::from(nat_h) > f64::from(target_h) * threshold;

        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (out_w, out_h) = if should_resize {
            (
                (f64::from(nat_w) * scale).round().max(1.0) as u32,
                (f64::from(nat_h) * scale).round().max(1.0) as u32,
            )
        } else {
            (nat_w, nat_h)
        };

        let key = format!(
            "{hash}|{out_w}x{out_h}|q{}|g{}",
            quality.jpeg_quality,
            u8::from(quality.grayscale)
        );
        if let Some(&idx) = self.index.get(&key) {
            return Some(self.images[idx].name.clone());
        }

        let processed = if should_resize {
            img.resize_exact(out_w, out_h, FilterType::Lanczos3)
        } else {
            img
        };

        let name = format!("Im{}", self.images.len());
        let pdf_img = encode_pdf_image(name.clone(), &processed, quality)?;
        let idx = self.images.len();
        self.images.push(pdf_img);
        self.index.insert(key, idx);
        Some(name)
    }
}

fn encode_pdf_image(name: String, img: &DynamicImage, quality: &ExportQuality) -> Option<PdfImage> {
    let (width, height) = img.dimensions();
    let has_alpha = matches!(
        img.color(),
        ColorType::Rgba8 | ColorType::Rgba16 | ColorType::La8 | ColorType::La16
    ) && img.to_rgba8().pixels().any(|p| p[3] < 255);

    if has_alpha {
        let rgba = img.to_rgba8();
        let mut alpha = Vec::with_capacity((width * height) as usize);
        if quality.grayscale {
            let mut gray = Vec::with_capacity((width * height) as usize);
            for p in rgba.pixels() {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let l = (0.2126 * f64::from(p[0])
                    + 0.7152 * f64::from(p[1])
                    + 0.0722 * f64::from(p[2]))
                .round()
                .clamp(0.0, 255.0) as u8;
                gray.push(l);
                alpha.push(p[3]);
            }
            Some(PdfImage {
                name,
                width,
                height,
                color_space: "/DeviceGray",
                filter: "/FlateDecode",
                data: deflate_level9(&gray),
                smask: Some(deflate_level9(&alpha)),
            })
        } else {
            let mut rgb = Vec::with_capacity((width * height * 3) as usize);
            for p in rgba.pixels() {
                rgb.extend_from_slice(&[p[0], p[1], p[2]]);
                alpha.push(p[3]);
            }
            Some(PdfImage {
                name,
                width,
                height,
                color_space: "/DeviceRGB",
                filter: "/FlateDecode",
                data: deflate_level9(&rgb),
                smask: Some(deflate_level9(&alpha)),
            })
        }
    } else if quality.grayscale {
        let gray = img.to_luma8();
        let mut buf = Cursor::new(Vec::new());
        let mut enc = JpegEncoder::new_with_quality(&mut buf, quality.jpeg_quality);
        enc.encode(gray.as_raw(), width, height, ColorType::L8.into())
            .ok()?;
        Some(PdfImage {
            name,
            width,
            height,
            color_space: "/DeviceGray",
            filter: "/DCTDecode",
            data: buf.into_inner(),
            smask: None,
        })
    } else {
        let rgb = img.to_rgb8();
        let mut buf = Cursor::new(Vec::new());
        let mut enc = JpegEncoder::new_with_quality(&mut buf, quality.jpeg_quality);
        enc.encode(rgb.as_raw(), width, height, ColorType::Rgb8.into())
            .ok()?;
        Some(PdfImage {
            name,
            width,
            height,
            color_space: "/DeviceRGB",
            filter: "/DCTDecode",
            data: buf.into_inner(),
            smask: None,
        })
    }
}

fn load_bytes(src: &str, asset_dir: Option<&Path>) -> Option<Vec<u8>> {
    if let Some(rest) = src.strip_prefix("data:") {
        let (_, b64) = rest.split_once(";base64,")?;
        return base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .ok();
    }
    if let Some(rel) = src.strip_prefix("asset:") {
        let dir = asset_dir?;
        let candidate = dir.join(rel.trim_start_matches(['/', '\\']));
        return std::fs::read(candidate).ok();
    }
    if let Some(path) = src.strip_prefix("file://") {
        let clean = path.trim_start_matches('/');
        let p = if cfg!(windows) {
            clean.replace('/', "\\")
        } else {
            format!("/{clean}")
        };
        return std::fs::read(p).ok();
    }
    if Path::new(src).is_absolute() {
        return std::fs::read(src).ok();
    }
    None
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(16);
    for b in &digest[..8] {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}
