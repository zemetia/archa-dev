//! Small JPEG previews of raster assets, cached by content hash under `<data dir>/cache/thumbs`.

use std::fs;

use archa_assets::AssetKind;

use crate::{Api, ApiError, Result};

const EDGE: u32 = 256;
const MAX_SOURCE_BYTES: u64 = 40 * 1024 * 1024;

impl Api {
    /// JPEG thumbnail (longest edge 256) of an image asset. Other kinds are `Unsupported`, so the UI shows an icon.
    pub fn asset_thumbnail(&self, rel: &str) -> Result<Vec<u8>> {
        let entry = self.asset_get(rel)?;
        let moving = entry.kind == AssetKind::Video || rel.to_ascii_lowercase().ends_with(".gif");
        if moving {
            return self.poster_thumbnail(rel, &entry.sha256);
        }
        let raster = entry.kind == AssetKind::Image && entry.size <= MAX_SOURCE_BYTES;
        if !raster {
            return Err(ApiError::Unsupported(
                "no thumbnail for this file".to_owned(),
            ));
        }
        let cache = self.data_dir.as_ref().map(|d| {
            d.join("cache")
                .join("thumbs")
                .join(format!("{}.jpg", entry.sha256))
        });
        if let Some(path) = &cache
            && let Ok(bytes) = fs::read(path)
        {
            return Ok(bytes);
        }
        let source = self.asset_abs_path(rel)?;
        let img = image::open(&source)
            .map_err(|e| ApiError::Unsupported(format!("cannot read image: {e}")))?;
        let mut out = Vec::new();
        image::DynamicImage::ImageRgb8(img.thumbnail(EDGE, EDGE).to_rgb8())
            .write_to(
                &mut std::io::Cursor::new(&mut out),
                image::ImageFormat::Jpeg,
            )
            .map_err(|e| ApiError::Unsupported(format!("cannot encode thumbnail: {e}")))?;
        if let Some(path) = cache {
            if let Some(dir) = path.parent() {
                let _ = fs::create_dir_all(dir);
            }
            let tmp = path.with_extension("tmp");
            if fs::write(&tmp, &out).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
        Ok(out)
    }

    /// First frame of a video or GIF through FFmpeg (the plugin or `PATH`); without FFmpeg the UI shows an icon.
    fn poster_thumbnail(&self, rel: &str, sha256: &str) -> Result<Vec<u8>> {
        let cache = self
            .data_dir
            .as_ref()
            .map(|d| d.join("cache").join("thumbs").join(format!("{sha256}.jpg")));
        if let Some(path) = &cache
            && let Ok(bytes) = fs::read(path)
        {
            return Ok(bytes);
        }
        let ffmpeg = archa_video::encode::locate_ffmpeg(&self.plugins_dir()?)?;
        let source = self.asset_abs_path(rel)?;
        let out = cache
            .unwrap_or_else(|| std::env::temp_dir().join(format!("archa-poster-{sha256}.jpg")));
        if let Some(dir) = out.parent() {
            let _ = fs::create_dir_all(dir);
        }
        archa_video::frames::poster(&ffmpeg, &source, &out, EDGE)?;
        Ok(fs::read(&out).map_err(|e| archa_assets::AssetError::io(&out, &e))?)
    }
}
