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
        let raster = entry.kind == AssetKind::Image
            && !rel.to_ascii_lowercase().ends_with(".gif")
            && entry.size <= MAX_SOURCE_BYTES;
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
}
