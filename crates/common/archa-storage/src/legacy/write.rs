//! Writing `.archa` files: the extension rule, an atomic write (temp file in the same folder, then rename) and the copy
//! of the `<name>-data/` folder that travels with a file on Save As.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::{Result, StorageError};

use super::electron::{assets_dir, data_dir, legacy_assets_dir};

/// Extension of an ArchaDev document.
pub const EXTENSION: &str = "archa";

/// The file a save goes to: absolute, and with the `.archa` extension added when it has none (`plan` -> `plan.archa`;
/// `plan.txt` -> `plan.txt.archa`, as v1 does).
pub fn normalize_target(path: &str) -> Result<PathBuf> {
    let trimmed = path.trim();
    let target = PathBuf::from(trimmed);
    if trimmed.is_empty() {
        return Err(save_error(&target, "no file name was given"));
    }
    if !target.is_absolute() {
        return Err(save_error(&target, "the path must be absolute"));
    }
    if target.file_name().is_none() {
        return Err(save_error(&target, "the path has no file name"));
    }
    let has_ext = target
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case(EXTENSION));
    if has_ext {
        Ok(target)
    } else {
        let mut name = target.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{EXTENSION}"));
        Ok(target.with_file_name(name))
    }
}

/// Writes `bytes` to `target` all or nothing: a temp file beside it is written, flushed and renamed over the target, so
/// a crash or a full disk leaves the previous file untouched. The temp file is removed on failure.
pub fn write_atomic(target: &Path, bytes: &[u8]) -> Result<()> {
    let dir = target
        .parent()
        .ok_or_else(|| save_error(target, "the path has no folder"))?;
    let name = target
        .file_name()
        .ok_or_else(|| save_error(target, "the path has no file name"))?;
    if !dir.is_dir() {
        return Err(save_error(target, "the folder does not exist"));
    }
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        name.to_string_lossy(),
        std::process::id()
    ));
    let written = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, target)
    })();
    written.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        save_error(target, &describe(&e))
    })
}

/// Encodes `doc` and writes it to `target` atomically.
pub fn save_file(target: &Path, doc: &archa_models::Document) -> Result<()> {
    write_atomic(target, &super::archa_file::encode(doc)?)
}

/// Copies the data folder of the file at `from` (`<name>-data/`, plus a pre-1.7.3 `<name>-asset/`) to where `to` expects
/// it. Existing files at the destination are kept; nothing is removed at the source. A no-op when both name the same file.
pub fn copy_data_dir(from: &Path, to: &Path) -> Result<()> {
    let (Some(src), Some(dst)) = (data_dir(from), data_dir(to)) else {
        return Ok(());
    };
    if src == dst {
        return Ok(());
    }
    if src.is_dir() {
        copy_tree(&src, &dst, to)?;
    }
    if let (Some(old), Some(assets)) = (legacy_assets_dir(from), assets_dir(to))
        && old.is_dir()
    {
        copy_tree(&old, &assets, to)?;
        // pre-1.7.3 images sat at the root of the folder and were addressed as `asset:images/<file>`
        for entry in std::fs::read_dir(&old)
            .map_err(|e| io_save(to, &e))?
            .flatten()
        {
            if entry.file_type().is_ok_and(|t| t.is_file()) {
                copy_file(
                    &entry.path(),
                    &assets.join("images").join(entry.file_name()),
                    to,
                )?;
            }
        }
    }
    Ok(())
}

fn copy_tree(src: &Path, dst: &Path, target: &Path) -> Result<()> {
    std::fs::create_dir_all(dst).map_err(|e| io_save(target, &e))?;
    for entry in std::fs::read_dir(src)
        .map_err(|e| io_save(target, &e))?
        .flatten()
    {
        let kind = entry.file_type().map_err(|e| io_save(target, &e))?;
        let to = dst.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &to, target)?;
        } else if kind.is_file() {
            copy_file(&entry.path(), &to, target)?;
        }
    }
    Ok(())
}

fn copy_file(from: &Path, to: &Path, target: &Path) -> Result<()> {
    if to.exists() {
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_save(target, &e))?;
    }
    std::fs::copy(from, to).map_err(|e| io_save(target, &e))?;
    Ok(())
}

fn io_save(target: &Path, e: &std::io::Error) -> StorageError {
    save_error(target, &describe(e))
}

fn save_error(path: &Path, reason: &str) -> StorageError {
    StorageError::Save {
        path: path.display().to_string(),
        reason: reason.to_owned(),
    }
}

/// A sentence a person can act on instead of the raw OS error.
fn describe(e: &std::io::Error) -> String {
    use std::io::ErrorKind;
    match e.kind() {
        ErrorKind::PermissionDenied => {
            "access was denied (the file may be read-only or open in another program)".into()
        }
        ErrorKind::NotFound => "the folder does not exist".into(),
        ErrorKind::StorageFull => "the disk is full".into(),
        ErrorKind::ReadOnlyFilesystem => "the location is read-only".into(),
        _ => e.to_string(),
    }
}
