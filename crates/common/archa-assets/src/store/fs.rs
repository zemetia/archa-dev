//! Low-level filesystem, hashing, indexing, and tree helpers for `AssetStore`.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use crate::error::{AssetError, Result};
use crate::layout;
use crate::model::{AssetEntry, AssetIndex, AssetKind, Origin};
use crate::safe_path;

pub(super) const INDEX_FILE: &str = ".index.json";
pub(super) const INDEX_TMP_FILE: &str = ".index.json.tmp";
pub(super) const TMP_DIR: &str = ".tmp";

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(super) fn lock_index(mutex: &Mutex<AssetIndex>) -> Result<MutexGuard<'_, AssetIndex>> {
    mutex
        .lock()
        .map_err(|_| AssetError::Invalid("asset index lock poisoned".to_owned()))
}

pub(super) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub(super) fn mtime_secs(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or_else(now_secs, |d| d.as_secs())
}

pub(super) fn is_top_folder(norm: &str) -> bool {
    norm == "generated" || layout::TOP_FOLDERS.contains(&norm)
}

pub(super) fn load_index(root: &Path) -> Result<AssetIndex> {
    let path = root.join(INDEX_FILE);
    match fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str(&raw).map_err(|e| AssetError::Json(e.to_string())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(AssetIndex::default()),
        Err(e) => Err(AssetError::io(&path, &e)),
    }
}

pub(super) fn save_index(root: &Path, index: &AssetIndex) -> Result<()> {
    let tmp = root.join(INDEX_TMP_FILE);
    let dest = root.join(INDEX_FILE);
    let bytes = serde_json::to_vec_pretty(index).map_err(|e| AssetError::Json(e.to_string()))?;
    let mut file = File::create(&tmp).map_err(|e| AssetError::io(&tmp, &e))?;
    file.write_all(&bytes)
        .map_err(|e| AssetError::io(&tmp, &e))?;
    file.sync_all().map_err(|e| AssetError::io(&tmp, &e))?;
    drop(file);
    fs::rename(&tmp, &dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        AssetError::io(&dest, &e)
    })
}

pub(super) fn hash_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).map_err(|e| AssetError::io(path, &e))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| AssetError::io(path, &e))?;
        if n == 0 {
            break;
        }
        if let Some(chunk) = buf.get(..n) {
            hasher.update(chunk);
        }
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    Ok(hex)
}

pub(super) fn image_dimensions(path: &Path, kind: AssetKind) -> (Option<u32>, Option<u32>) {
    if kind != AssetKind::Image {
        return (None, None);
    }
    let dims = image::ImageReader::open(path)
        .ok()
        .and_then(|r| r.with_guessed_format().ok())
        .and_then(|r| r.into_dimensions().ok());
    match dims {
        Some((w, h)) => (Some(w), Some(h)),
        None => (None, None),
    }
}

pub(super) fn extension_of(name: &str) -> &str {
    Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
}

pub(super) fn split_stem_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(idx) if idx > 0 => (&name[..idx], &name[idx..]),
        _ => (name, ""),
    }
}

pub(crate) fn pick_unique_name(dir: &Path, desired: &str, taken: &HashSet<&str>) -> String {
    let clean = safe_path::sanitize_name(desired);
    if !dir.join(&clean).exists() && !taken.contains(clean.as_str()) {
        return clean;
    }
    let (stem, ext) = split_stem_ext(&clean);
    let mut n: u32 = 2;
    loop {
        let candidate = format!("{stem}-{n}{ext}");
        if !dir.join(&candidate).exists() && !taken.contains(candidate.as_str()) {
            return candidate;
        }
        n = n.saturating_add(1);
    }
}

pub(super) fn temp_file_path(root: &Path) -> Result<PathBuf> {
    let tmp_dir = root.join(TMP_DIR);
    fs::create_dir_all(&tmp_dir).map_err(|e| AssetError::io(&tmp_dir, &e))?;
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let pid = std::process::id();
    Ok(tmp_dir.join(format!("{pid}-{nanos}-{seq}.tmp")))
}

pub(super) fn copy_atomic(src: &Path, dest: &Path, root: &Path) -> Result<()> {
    let tmp = temp_file_path(root)?;
    if let Err(e) = fs::copy(src, &tmp) {
        let _ = fs::remove_file(&tmp);
        return Err(AssetError::io(src, &e));
    }
    if let Some(parent) = dest.parent()
        && let Err(e) = fs::create_dir_all(parent)
    {
        let _ = fs::remove_file(&tmp);
        return Err(AssetError::io(parent, &e));
    }
    fs::rename(&tmp, dest).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        AssetError::io(dest, &e)
    })
}

pub(super) fn validate_single_segment(new_name: &str) -> Result<String> {
    if new_name.contains(['/', '\\', '\0']) {
        return Err(AssetError::Invalid(format!(
            "new name must not contain path separators: {new_name}"
        )));
    }
    let clean = safe_path::sanitize_name(new_name);
    let segs = safe_path::segments(&clean)?;
    if segs.len() != 1 {
        return Err(AssetError::Invalid(format!("invalid name: {new_name}")));
    }
    Ok(clean)
}

pub(super) fn file_exists_regular(root: &Path, rel: &str) -> bool {
    safe_path::resolve(root, rel).is_ok_and(|p| {
        p.symlink_metadata()
            .is_ok_and(|m| !m.file_type().is_symlink() && m.is_file())
    })
}

pub(super) fn scan_disk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<()> {
    let entries = fs::read_dir(dir).map_err(|e| AssetError::io(dir, &e))?;
    for item in entries {
        let item = item.map_err(|e| AssetError::io(dir, &e))?;
        let os_name = item.file_name();
        let Some(name) = os_name.to_str() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let ft = item
            .file_type()
            .map_err(|e| AssetError::io(&item.path(), &e))?;
        if ft.is_symlink() {
            continue;
        }
        let rel = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}/{name}")
        };
        if ft.is_dir() {
            scan_disk(&item.path(), &rel, out)?;
        } else if ft.is_file() {
            out.push(rel);
        }
    }
    Ok(())
}

pub(super) fn build_entry(
    full_path: &Path,
    rel: String,
    origin: Origin,
    source: Option<String>,
    added_at: u64,
    precomputed_sha: Option<String>,
    precomputed_size: Option<u64>,
) -> Result<AssetEntry> {
    let size = match precomputed_size {
        Some(s) => s,
        None => fs::metadata(full_path)
            .map_err(|e| AssetError::io(full_path, &e))?
            .len(),
    };
    let sha256 = match precomputed_sha {
        Some(s) => s,
        None => hash_file(full_path)?,
    };
    let kind = layout::kind_of(extension_of(&rel));
    let (width, height) = image_dimensions(full_path, kind);
    Ok(AssetEntry {
        path: rel,
        kind,
        origin,
        size,
        sha256,
        added_at,
        width,
        height,
        duration: None,
        source,
    })
}

pub(super) fn count_under(entries: &[AssetEntry], folder: &str) -> usize {
    if folder.is_empty() {
        return entries.len();
    }
    let prefix = format!("{folder}/");
    entries
        .iter()
        .filter(|e| e.path.starts_with(&prefix))
        .count()
}

pub(super) fn replace_path_prefix(entries: &mut [AssetEntry], old_rel: &str, new_rel: &str) {
    let old_prefix = format!("{old_rel}/");
    for entry in entries {
        if entry.path == old_rel {
            new_rel.clone_into(&mut entry.path);
        } else if let Some(rest) = entry.path.strip_prefix(&old_prefix) {
            entry.path = format!("{new_rel}/{rest}");
        }
    }
}

pub(super) fn file_name_str(path: &Path) -> Option<String> {
    path.file_name().and_then(|n| n.to_str()).map(str::to_owned)
}

pub(super) fn parent_rel(norm: &str) -> &str {
    match norm.rfind('/') {
        Some(idx) => &norm[..idx],
        None => "",
    }
}

pub(super) fn base_rel(norm: &str) -> &str {
    match norm.rfind('/') {
        Some(idx) => &norm[idx + 1..],
        None => norm,
    }
}
