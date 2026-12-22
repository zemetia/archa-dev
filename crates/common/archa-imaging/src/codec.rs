//! Image decoding, encoding, MIME sniffing, and size-capped compression.

use std::io::Cursor;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{
    DynamicImage, ImageEncoder, ImageFormat, RgbaImage as DynRgbaImage, codecs::jpeg::JpegEncoder,
    codecs::png::PngEncoder,
};

use crate::{EncodeFormat, ImagingError, Result, RgbaImage, choose_format, fit_within, resize};

/// Default longest side for images embedded in canvas documents (matches Electron `EMBED_SIDE`).
pub const EMBED_SIDE: u32 = 2048;

/// Default longest side for image previews (matches Electron `PREVIEW_SIDE`).
pub const PREVIEW_SIDE: u32 = 1024;

/// Default JPEG quality when encoding opaque photos for canvas embedding (matches Electron `toJPEG(90)`).
pub const DEFAULT_JPEG_QUALITY: u8 = 90;

/// Maximum decoded image pixel count (64 MP) to protect against decompression bombs.
pub const MAX_PIXELS: u64 = 64 * 1024 * 1024;

/// Sniffs the MIME type from the leading magic bytes of an image buffer.
#[must_use]
pub fn sniff_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.starts_with(b"BM") {
        return Some("image/bmp");
    }
    let head = bytes.iter().take(256).copied().collect::<Vec<u8>>();
    if let Ok(text) = std::str::from_utf8(&head) {
        let trimmed = text.trim_start();
        if trimmed.starts_with("<svg") || (trimmed.starts_with("<?xml") && trimmed.contains("<svg"))
        {
            return Some("image/svg+xml");
        }
    }
    None
}

/// Decodes PNG, JPEG, or WebP bytes into a straight-alpha [`RgbaImage`], enforcing [`MAX_PIXELS`]
/// and `image::Limits` against decompression bombs.
pub fn decode(bytes: &[u8]) -> Result<(RgbaImage, &'static str)> {
    let format = image::guess_format(bytes).map_err(|e| ImagingError::Codec(e.to_string()))?;
    let mime = match format {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::WebP => "image/webp",
        other => {
            return Err(ImagingError::Codec(format!(
                "unsupported image format: {other:?}"
            )));
        }
    };
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(MAX_PIXELS * 4);
    reader.limits(limits);
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| ImagingError::Codec(e.to_string()))?;
    let pixels = u64::from(w).saturating_mul(u64::from(h));
    if w == 0 || h == 0 || pixels > MAX_PIXELS {
        return Err(ImagingError::Codec(format!(
            "image dimensions {w}x{h} exceed maximum allowed {MAX_PIXELS} pixels"
        )));
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(MAX_PIXELS * 4);
    reader.limits(limits);
    let dyn_img = reader
        .decode()
        .map_err(|e| ImagingError::Codec(e.to_string()))?;
    let rgba = dyn_img.to_rgba8();
    let (dw, dh) = rgba.dimensions();
    Ok((RgbaImage::new(dw, dh, rgba.into_raw())?, mime))
}

/// Parses a `data:image/...;base64,...` URL into raw bytes and optional declared MIME type.
pub fn parse_data_url(data_url: &str) -> Result<(Vec<u8>, Option<String>)> {
    let rest = data_url
        .strip_prefix("data:")
        .ok_or_else(|| ImagingError::InvalidDataUrl("missing data: prefix".to_owned()))?;
    let (meta, b64) = rest.split_once(";base64,").ok_or_else(|| {
        ImagingError::InvalidDataUrl("only base64 data URLs are supported".to_owned())
    })?;
    let mime = if meta.is_empty() {
        None
    } else {
        Some(meta.trim().to_ascii_lowercase())
    };
    let compact: String = b64.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let bytes = STANDARD
        .decode(compact.as_bytes())
        .map_err(|e| ImagingError::InvalidDataUrl(e.to_string()))?;
    Ok((bytes, mime))
}

/// Decodes a `data:image/...;base64,...` URL into an [`RgbaImage`].
pub fn decode_data_url(data_url: &str) -> Result<(RgbaImage, &'static str)> {
    let (bytes, _declared) = parse_data_url(data_url)?;
    decode(&bytes)
}

/// Encodes an [`RgbaImage`] as PNG bytes.
pub fn encode_png(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let encoder = PngEncoder::new(&mut out);
    encoder
        .write_image(
            image.pixels(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| ImagingError::Codec(e.to_string()))?;
    Ok(out)
}

/// Encodes an [`RgbaImage`] as JPEG bytes (dropping alpha by compositing straight RGB).
pub fn encode_jpeg(image: &RgbaImage, quality: u8) -> Result<Vec<u8>> {
    let q = quality.clamp(1, 100);
    let dyn_buf = DynRgbaImage::from_raw(image.width(), image.height(), image.pixels().to_vec())
        .ok_or(ImagingError::InvalidDimensions {
            width: image.width(),
            height: image.height(),
        })?;
    let rgb = DynamicImage::ImageRgba8(dyn_buf).into_rgb8();
    let mut out = Vec::new();
    let mut cursor = Cursor::new(&mut out);
    let mut encoder = JpegEncoder::new_with_quality(&mut cursor, q);
    encoder
        .encode_image(&rgb)
        .map_err(|e| ImagingError::Codec(e.to_string()))?;
    Ok(out)
}

/// Encodes an [`RgbaImage`] as a base64 `data:` URL in the requested format.
pub fn encode_data_url(
    image: &RgbaImage,
    format: EncodeFormat,
    jpeg_quality: u8,
) -> Result<String> {
    let (bytes, mime) = match format {
        EncodeFormat::Png => (encode_png(image)?, "image/png"),
        EncodeFormat::Jpeg => (encode_jpeg(image, jpeg_quality)?, "image/jpeg"),
    };
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

/// Resizes down (never upscales) so the longest side is at most `max_side`, then encodes as PNG when
/// alpha is present or JPEG when opaque (unless `prefer_jpeg` is false).
pub fn compress_to_fit(
    image: &RgbaImage,
    max_side: u32,
    prefer_jpeg: bool,
    jpeg_quality: u8,
) -> Result<(Vec<u8>, &'static str)> {
    let (target_w, target_h) = fit_within(image.width(), image.height(), max_side, max_side);
    let fitted = if target_w != image.width() || target_h != image.height() {
        resize(image, target_w, target_h)?
    } else {
        image.clone()
    };
    let format = if prefer_jpeg {
        choose_format(&fitted)
    } else {
        EncodeFormat::Png
    };
    match format {
        EncodeFormat::Png => Ok((encode_png(&fitted)?, "image/png")),
        EncodeFormat::Jpeg => Ok((encode_jpeg(&fitted, jpeg_quality)?, "image/jpeg")),
    }
}
