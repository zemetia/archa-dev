//! Import and registration operations on `AssetStore`.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use crate::error::{AssetError, Result};
use crate::layout;
use crate::model::{AssetEntry, Origin};
use crate::safe_path;

use super::fs as sfs;
use super::{AssetStore, ImportRequest};

/// The entry whose file really holds the bytes hashed to `sha256`. The hash in the index is only a hint: a
/// library file changed on disk since it was indexed must not swallow an import of its old content. Such an
/// entry gets its real size and hash back instead (the `bool`: the index changed and must be saved).
fn find_duplicate(
    root: &Path,
    entries: &mut [AssetEntry],
    sha256: &str,
    size: u64,
) -> Result<(Option<AssetEntry>, bool)> {
    let mut refreshed = false;
    for entry in entries.iter_mut().filter(|e| e.sha256 == sha256) {
        if !sfs::file_exists_regular(root, &entry.path) {
            continue;
        }
        let path = safe_path::resolve(root, &entry.path)?;
        let on_disk = fs::metadata(&path)
            .map_err(|e| AssetError::io(&path, &e))?
            .len();
        let actual = sfs::hash_file(&path)?;
        if on_disk == size && actual == sha256 {
            return Ok((Some(entry.clone()), refreshed));
        }
        entry.size = on_disk;
        entry.sha256 = actual;
        refreshed = true;
    }
    Ok((None, refreshed))
}

impl AssetStore {
    /// Imports a local file into the library, deduplicating by SHA-256.
    pub fn import(&self, req: ImportRequest) -> Result<AssetEntry> {
        self.import_checked(req).map(|(entry, _)| entry)
    }

    /// Same as [`Self::import`], also returning `true` if a new entry was added (false if deduped).
    pub(crate) fn import_checked(&self, req: ImportRequest) -> Result<(AssetEntry, bool)> {
        let mut index = sfs::lock_index(&self.index)?;
        let meta = fs::symlink_metadata(&req.source).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AssetError::NotFound(req.source.display().to_string())
            } else {
                AssetError::io(&req.source, &e)
            }
        })?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(AssetError::Invalid(format!(
                "source is not a regular file: {}",
                req.source.display()
            )));
        }
        let size = meta.len();
        if let Some(max) = req.max_bytes
            && size > max
        {
            return Err(AssetError::Invalid(format!(
                "file size ({size} bytes) exceeds maximum allowed ({max} bytes)"
            )));
        }

        let sha256 = sfs::hash_file(&req.source)?;
        let (duplicate, refreshed) = find_duplicate(&self.root, &mut index.entries, &sha256, size)?;
        if let Some(existing) = duplicate {
            if refreshed {
                sfs::save_index(&self.root, &index)?;
            }
            return Ok((existing, false));
        }

        let orig_name = sfs::file_name_str(&req.source).unwrap_or_else(|| "file".to_owned());
        let desired_name = safe_path::sanitize_name(req.name.as_deref().unwrap_or(&orig_name));
        let kind = layout::kind_of(sfs::extension_of(&desired_name));
        let generated = matches!(req.origin, Origin::AiGenerated | Origin::Exported);
        let folder = match req.folder.as_deref() {
            Some(f) => safe_path::normalize(f)?,
            None => layout::default_folder(kind, generated).to_owned(),
        };
        let folder_path = safe_path::resolve(&self.root, &folder)?;
        if folder_path.is_file() {
            return Err(AssetError::Exists(folder));
        }
        fs::create_dir_all(&folder_path).map_err(|e| AssetError::io(&folder_path, &e))?;

        let taken: HashSet<&str> = index
            .entries
            .iter()
            .filter_map(|e| {
                if folder.is_empty() {
                    (!e.path.contains('/')).then_some(e.path.as_str())
                } else {
                    e.path
                        .strip_prefix(&folder)
                        .and_then(|r| r.strip_prefix('/'))
                        .filter(|r| !r.contains('/'))
                }
            })
            .collect();
        let final_name = sfs::pick_unique_name(&folder_path, &desired_name, &taken);
        let rel = if folder.is_empty() {
            final_name
        } else {
            format!("{folder}/{final_name}")
        };
        let dest = safe_path::resolve(&self.root, &rel)?;

        sfs::copy_atomic(&req.source, &dest, &self.root)?;
        let source_label = req.source_label.or(Some(orig_name));
        let entry = sfs::build_entry(
            &dest,
            rel,
            req.origin,
            source_label,
            sfs::now_secs(),
            Some(sha256),
            Some(size),
        )?;
        index.entries.push(entry.clone());
        sfs::save_index(&self.root, &index)?;
        Ok((entry, true))
    }

    /// Writes `bytes` to a temporary file inside the library and imports it using the same
    /// deduplication and placement rules as [`Self::import`].
    pub fn import_bytes(
        &self,
        bytes: &[u8],
        file_name: &str,
        folder: Option<&str>,
        origin: Origin,
        source_label: Option<String>,
    ) -> Result<AssetEntry> {
        let tmp = sfs::temp_file_path(&self.root)?;
        let write_result = (|| -> Result<()> {
            let mut file = File::create(&tmp).map_err(|e| AssetError::io(&tmp, &e))?;
            file.write_all(bytes)
                .map_err(|e| AssetError::io(&tmp, &e))?;
            file.sync_all().map_err(|e| AssetError::io(&tmp, &e))?;
            Ok(())
        })();
        if let Err(e) = write_result {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        let req = ImportRequest {
            source: tmp.clone(),
            folder: folder.map(str::to_owned),
            name: Some(file_name.to_owned()),
            origin,
            source_label: source_label.or_else(|| Some(file_name.to_owned())),
            max_bytes: None,
        };
        let res = self.import(req);
        let _ = fs::remove_file(&tmp);
        res
    }

    /// Indexes a file that is already inside the library, replacing any existing entry at `rel`.
    pub fn register_existing(
        &self,
        rel: &str,
        origin: Origin,
        source_label: Option<String>,
    ) -> Result<AssetEntry> {
        let norm = safe_path::normalize(rel)?;
        let full = safe_path::resolve(&self.root, &norm)?;
        let mut index = sfs::lock_index(&self.index)?;
        let meta = fs::symlink_metadata(&full).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AssetError::NotFound(norm.clone())
            } else {
                AssetError::io(&full, &e)
            }
        })?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(AssetError::Invalid(format!(
                "path is not a regular file: {norm}"
            )));
        }
        let source = source_label.or_else(|| sfs::file_name_str(&full));
        let entry = sfs::build_entry(
            &full,
            norm.clone(),
            origin,
            source,
            sfs::mtime_secs(&meta),
            None,
            Some(meta.len()),
        )?;
        index.entries.retain(|e| e.path != norm);
        index.entries.push(entry.clone());
        sfs::save_index(&self.root, &index)?;
        Ok(entry)
    }
}
