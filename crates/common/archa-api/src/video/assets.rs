use std::fs;
use std::path::Path;

use archa_video::VideoError;

use crate::{Api, ApiError, Result};

const MAX_ASSET_BYTES: u64 = 25 * 1024 * 1024;
const PICTURE_EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

impl Api {
    /// Copies a picture into the video cache dir and returns its file name for `AssetRef.file`.
    /// Big files stay out of the project: the spec only names them.
    pub fn video_import_asset(&self, id: &str, source: &Path) -> Result<String> {
        let ext = source
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .filter(|e| PICTURE_EXTENSIONS.contains(&e.as_str()))
            .ok_or_else(|| {
                ApiError::Unsupported("assets must be png, jpg or webp pictures".to_owned())
            })?;
        let meta = fs::metadata(source).map_err(|e| VideoError::io(source, &e))?;
        if meta.len() > MAX_ASSET_BYTES {
            return Err(ApiError::Unsupported(
                "picture is larger than 25 MB".to_owned(),
            ));
        }
        let dir = self.video_cache_dir(id)?.join("assets");
        fs::create_dir_all(&dir).map_err(|e| VideoError::io(&dir, &e))?;
        let stem = source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("picture");
        let stem: String = stem
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let name = format!("{stem}.{ext}");
        let target = dir.join(&name);
        fs::copy(source, &target).map_err(|e| VideoError::io(&target, &e))?;
        Ok(name)
    }

    /// Bytes of a cached picture (for the sandbox, which cannot read files).
    pub fn video_read_asset(&self, id: &str, file: &str) -> Result<Vec<u8>> {
        if file.contains(['/', '\\']) || file.starts_with('.') {
            return Err(ApiError::Unsupported(format!("bad asset name \"{file}\"")));
        }
        let path = self.video_cache_dir(id)?.join("assets").join(file);
        Ok(fs::read(&path).map_err(|e| VideoError::io(&path, &e))?)
    }
}
