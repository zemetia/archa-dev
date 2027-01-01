//! Opening and saving `.archa` documents (the Electron app's format), plus the scan of its `ARCHA_HOME`.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use archa_models::{Document, ImportReport};

pub use super::archa_file::{Peek, decode, encode, peek};
pub use super::write::{copy_data_dir, normalize_target, save_file, write_atomic};
use crate::{Result, StorageError};

/// Prefix of an image source stored in the document's asset folder.
pub const ASSET_SCHEME: &str = "asset:";

/// A document read from a `.archa` file, with where it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct LegacyDocument {
    pub document: Document,
    pub path: PathBuf,
    pub report: ImportReport,
    /// File modification time, Unix seconds.
    pub modified_at: i64,
}

/// Reads `path` (never writes to it or beside it).
pub fn open(path: &Path) -> Result<LegacyDocument> {
    let bytes = std::fs::read(path)?;
    let (document, report) = decode(&bytes)?;
    Ok(LegacyDocument {
        document,
        path: path.to_path_buf(),
        report,
        modified_at: modified_secs(path),
    })
}

/// Reads only the manifest of `path` (id, name, page count) and its modification time.
pub fn peek_file(path: &Path) -> Result<(Peek, i64)> {
    Ok((peek(&std::fs::read(path)?)?, modified_secs(path)))
}

fn modified_secs(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn stem(path: &Path) -> Option<String> {
    Some(path.file_stem()?.to_string_lossy().into_owned())
}

/// `<dir>/<name>-data/`: everything that belongs to the document but not inside the `.archa` file.
#[must_use]
pub fn data_dir(archa: &Path) -> Option<PathBuf> {
    Some(archa.parent()?.join(format!("{}-data", stem(archa)?)))
}

/// `<dir>/<name>-data/assets/` next to the file (since 1.7.3).
#[must_use]
pub fn assets_dir(archa: &Path) -> Option<PathBuf> {
    Some(data_dir(archa)?.join("assets"))
}

/// `<dir>/<name>-asset/` (before 1.7.3: images at its root).
#[must_use]
pub fn legacy_assets_dir(archa: &Path) -> Option<PathBuf> {
    Some(archa.parent()?.join(format!("{}-asset", stem(archa)?)))
}

/// Bytes of an `asset:images/<file>` source of the document stored at `archa`. Only plain relative paths inside the
/// asset folder resolve (no `..`, no absolute paths).
pub fn read_asset(archa: &Path, src: &str) -> Result<Vec<u8>> {
    let rel = src
        .strip_prefix(ASSET_SCHEME)
        .ok_or_else(|| StorageError::AssetNotFound(src.to_owned()))?;
    let parts: Vec<&str> = rel.split('/').collect();
    let plain = !parts.is_empty()
        && parts
            .iter()
            .all(|p| !p.is_empty() && *p != "." && *p != ".." && !p.contains(['\\', ':']));
    if !plain {
        return Err(StorageError::AssetNotFound(src.to_owned()));
    }
    let mut candidates = Vec::new();
    if let Some(dir) = assets_dir(archa) {
        candidates.push(parts.iter().fold(dir, |p, part| p.join(part)));
    }
    if let Some(dir) = legacy_assets_dir(archa) {
        candidates.push(parts.iter().fold(dir.clone(), |p, part| p.join(part)));
        // pre-1.7.3 kept images at the root of the folder
        candidates.push(dir.join(parts[parts.len() - 1]));
    }
    for file in candidates {
        if let Ok(bytes) = std::fs::read(&file) {
            return Ok(bytes);
        }
    }
    Err(StorageError::AssetNotFound(src.to_owned()))
}

/// `.archa` files in `<project>/.design/`, newest first.
#[must_use]
pub fn project_files(project_root: &Path) -> Vec<(PathBuf, i64)> {
    let dir = project_root.join(".design");
    let mut files: Vec<(PathBuf, i64)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("archa"))
        })
        .map(|p| {
            let t = modified_secs(&p);
            (p, t)
        })
        .collect();
    files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    files
}

/// What the Electron app keeps under `ARCHA_HOME` (default `~/.archadev`), see
/// docs/knowledge/02-feature-inventory.md → "Runtime data".
pub const KNOWN_ENTRIES: &[&str] = &[
    "chats",
    "profiles",
    "skills",
    "skills.json",
    "memory",
    "mcp.json",
    "libraries",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyEntry {
    pub name: &'static str,
    pub path: PathBuf,
    pub exists: bool,
}

/// Looks for known Electron-era data under `archa_home` without reading or changing it.
#[must_use]
pub fn scan(archa_home: &Path) -> Vec<LegacyEntry> {
    KNOWN_ENTRIES
        .iter()
        .map(|name| {
            let path = archa_home.join(name);
            LegacyEntry {
                name,
                exists: path.exists(),
                path,
            }
        })
        .collect()
}

/// Copies settings, chats and libraries into the new store. Not built yet (phase 5).
pub fn import(_archa_home: &Path) -> Result<()> {
    Err(StorageError::NotImplemented("electron legacy import"))
}
