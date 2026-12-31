//! Writing a set of generated export files (HTML + CSS + assets) next to a chosen path.

use std::path::Path;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;

use crate::{Api, ApiError, Result};

/// Largest single file accepted from the UI (decoded), so a runaway payload cannot fill the disk.
const MAX_FILE_BYTES: usize = 256 * 1024 * 1024;

/// One generated file: a relative `path` plus its content as `text` (UTF-8) or `base64` (binary).
#[derive(Clone, Debug, Deserialize)]
pub struct ExportFileInput {
    pub path: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub base64: Option<String>,
}

impl Api {
    /// Writes the UI-generated `files` inside `dir` (never outside it) and returns the absolute paths.
    ///
    /// # Errors
    /// Fails on bad base64, an oversized file, a path leaving `dir`, or an I/O error.
    pub fn write_export_files(&self, dir: &Path, files: &[ExportFileInput]) -> Result<Vec<String>> {
        let mut decoded = Vec::with_capacity(files.len());
        for f in files {
            let data = match (&f.text, &f.base64) {
                (Some(t), None) => t.clone().into_bytes(),
                (None, Some(b)) => STANDARD
                    .decode(b)
                    .map_err(|e| ApiError::Unsupported(format!("{}: bad base64: {e}", f.path)))?,
                _ => {
                    return Err(ApiError::Unsupported(format!(
                        "{}: give exactly one of text or base64",
                        f.path
                    )));
                }
            };
            if data.len() > MAX_FILE_BYTES {
                return Err(ApiError::Unsupported(format!("{}: file too large", f.path)));
            }
            decoded.push(archa_export::html::ExportFile {
                path: f.path.clone(),
                data,
            });
        }
        Ok(archa_export::html::write_files_inside(dir, &decoded)?)
    }
}
