//! Chat image attachment validation, temp-file lifecycle, and per-adapter formatting.
//!
//! - Validates MIME type (`image/png`, `image/jpeg`, `image/webp`), count, and decoded byte limits.
//! - Writes temp files only for adapters that read images from disk (`agy`, `codex`) and deletes
//!   them automatically on drop (whether the run finishes, fails, times out, or is stopped).
//! - Builds multimodal `stream-json` stdin blocks for Claude Code (no temp files or Read tool needed).

use std::fmt::Write as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::adapters::AdapterId;
use super::runner::ensure_private_dir;
use crate::{AiError, Result};

/// Maximum number of pasted images accepted per chat turn (matches renderer `MAX_CHAT_IMAGES`).
pub const MAX_CHAT_IMAGES: usize = 6;
/// Maximum decoded size of a single chat image (5 MiB).
pub const MAX_CHAT_IMAGE_BYTES: usize = 5 * 1024 * 1024;
/// Maximum combined decoded size of all images in one turn (20 MiB).
pub const MAX_CHAT_IMAGES_TOTAL_BYTES: usize = 20 * 1024 * 1024;
/// Stale temp image files older than this are swept on the next run.
const ORPHAN_IMAGE_MAX_AGE: Duration = Duration::from_secs(3600);

/// One image attached to a chat message (`ChatImage` from the composer, ignoring UI-only `thumb`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatImageInput {
    pub mime: String,
    pub data: String,
}

/// Validated, decoded image ready to be serialized as base64 or written to a temp file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedChatImage {
    /// 1-based index matching the `[Image #N]` badge in the user's prompt.
    pub index: usize,
    pub mime: &'static str,
    pub ext: &'static str,
    pub bytes: Vec<u8>,
    pub base64: String,
}

/// RAII guard for per-run temp image files; removes every written file on drop.
#[derive(Debug)]
pub struct TempImageFiles {
    paths: Vec<PathBuf>,
}

impl TempImageFiles {
    #[must_use]
    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }
}

impl Drop for TempImageFiles {
    fn drop(&mut self) {
        for path in &self.paths {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn normalize_mime(raw: &str) -> Result<(&'static str, &'static str)> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "image/png" => Ok(("image/png", "png")),
        "image/jpeg" | "image/jpg" => Ok(("image/jpeg", "jpg")),
        "image/webp" => Ok(("image/webp", "webp")),
        other => Err(AiError::Agent(format!(
            "unsupported image format `{other}` (allowed: png, jpeg, webp)"
        ))),
    }
}

fn strip_data_url_prefix(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("data:")
        && let Some((_, payload)) = rest.split_once(";base64,")
    {
        return payload;
    }
    trimmed
}

/// Validates count, MIME type, base64 encoding, and byte limits for all images in a turn.
///
/// # Errors
/// Returns [`AiError::Agent`] when limits are exceeded, format is unsupported, or base64 is invalid.
pub fn validate_chat_images(images: &[ChatImageInput]) -> Result<Vec<ValidatedChatImage>> {
    if images.len() > MAX_CHAT_IMAGES {
        return Err(AiError::Agent(format!(
            "too many images ({}); maximum is {MAX_CHAT_IMAGES}",
            images.len()
        )));
    }
    let mut out = Vec::with_capacity(images.len());
    let mut total_bytes = 0usize;
    for (i, img) in images.iter().enumerate() {
        let index = i + 1;
        let (mime, ext) = normalize_mime(&img.mime)?;
        let raw_payload = strip_data_url_prefix(&img.data);
        let cleaned: String = raw_payload
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .collect();
        if cleaned.is_empty() {
            return Err(AiError::Agent(format!("image #{index} is empty")));
        }
        let bytes = STANDARD
            .decode(&cleaned)
            .map_err(|e| AiError::Agent(format!("image #{index} has invalid base64: {e}")))?;
        if bytes.is_empty() {
            return Err(AiError::Agent(format!("image #{index} is empty")));
        }
        if bytes.len() > MAX_CHAT_IMAGE_BYTES {
            return Err(AiError::Agent(format!(
                "image #{index} exceeds maximum size ({} bytes > {MAX_CHAT_IMAGE_BYTES} bytes)",
                bytes.len()
            )));
        }
        total_bytes = total_bytes.saturating_add(bytes.len());
        if total_bytes > MAX_CHAT_IMAGES_TOTAL_BYTES {
            return Err(AiError::Agent(format!(
                "attached images exceed total size limit ({total_bytes} bytes > {MAX_CHAT_IMAGES_TOTAL_BYTES} bytes)"
            )));
        }
        out.push(ValidatedChatImage {
            index,
            mime,
            ext,
            bytes,
            base64: cleaned,
        });
    }
    Ok(out)
}

/// Returns the dedicated temp directory for per-run chat images (`<temp_dir>/archadev-chat-images`).
#[must_use]
pub fn image_temp_dir() -> PathBuf {
    std::env::temp_dir().join("archadev-chat-images")
}

/// Removes orphaned `img-*` files older than one hour from `dir` (best-effort, ignores errors).
pub fn cleanup_orphan_image_files(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with("img-") {
            continue;
        }
        let is_stale = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > ORPHAN_IMAGE_MAX_AGE);
        if is_stale {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Writes validated images into `dir` as `img-<run_id>-<index>.<ext>` (mode `0600` on Unix).
///
/// The returned [`TempImageFiles`] guard tracks each file immediately after opening so partial
/// writes are still cleaned up if a later image fails.
///
/// # Errors
/// Returns [`AiError::Agent`] if the directory cannot be created or a file cannot be written.
pub fn write_temp_images(
    dir: &Path,
    run_id: &str,
    images: &[ValidatedChatImage],
) -> Result<TempImageFiles> {
    if images.is_empty() {
        return Ok(TempImageFiles { paths: Vec::new() });
    }
    ensure_private_dir(dir)?;
    let mut guard = TempImageFiles {
        paths: Vec::with_capacity(images.len()),
    };
    for img in images {
        let path = dir.join(format!("img-{run_id}-{}.{}", img.index, img.ext));
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts
            .open(&path)
            .map_err(|e| AiError::Agent(format!("create temp image #{}: {e}", img.index)))?;
        guard.paths.push(path);
        file.write_all(&img.bytes)
            .map_err(|e| AiError::Agent(format!("write temp image #{}: {e}", img.index)))?;
    }
    Ok(guard)
}

/// Builds the prompt suffix mapping 1-based `[Image #N]` badges to exact saved temp file paths.
#[must_use]
pub fn format_image_paths_note(adapter: AdapterId, paths: &[PathBuf]) -> String {
    if paths.is_empty() {
        return String::new();
    }
    let mut out = String::from(match adapter {
        AdapterId::Agy => {
            "Attached images (you may call view_file on these exact image paths to inspect them):"
        }
        AdapterId::Claude | AdapterId::Codex => "Attached images:",
    });
    for (i, path) in paths.iter().enumerate() {
        let _ = write!(out, "\n- [Image #{}]: {}", i + 1, path.display());
    }
    out
}

/// Builds the NDJSON line for Claude Code `--input-format stream-json` containing the prompt
/// text and base64 image blocks labeled `[Image #N]` in badge order.
#[must_use]
pub fn claude_multimodal_stdin(prompt: &str, images: &[ValidatedChatImage]) -> String {
    let mut content: Vec<Value> = Vec::with_capacity(1 + images.len() * 2);
    content.push(json!({ "type": "text", "text": prompt }));
    for img in images {
        content.push(json!({ "type": "text", "text": format!("[Image #{}]:", img.index) }));
        content.push(json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": img.mime,
                "data": img.base64,
            }
        }));
    }
    let ndjson = json!({
        "type": "user",
        "message": {
            "role": "user",
            "content": content,
        }
    });
    format!("{ndjson}\n")
}
