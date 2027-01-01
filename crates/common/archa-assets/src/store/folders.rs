//! Folder and entry mutation helpers on `AssetStore`: mkdir, rename, move, delete.

use std::fs;

use crate::error::{AssetError, Result};
use crate::safe_path;

use super::AssetStore;
use super::fs as sfs;

impl AssetStore {
    /// Creates a folder (and any missing parents) inside the library.
    pub fn mkdir(&self, rel: &str) -> Result<()> {
        let norm = safe_path::normalize(rel)?;
        if norm.is_empty() {
            return Ok(());
        }
        let full = safe_path::resolve(&self.root, &norm)?;
        let _index = sfs::lock_index(&self.index)?;
        if full.is_file() {
            return Err(AssetError::Exists(norm));
        }
        fs::create_dir_all(&full).map_err(|e| AssetError::io(&full, &e))
    }

    /// Renames a file or folder in place and returns its new relative path.
    pub fn rename(&self, rel: &str, new_name: &str) -> Result<String> {
        let norm = safe_path::normalize(rel)?;
        if norm.is_empty() || sfs::is_top_folder(&norm) {
            return Err(AssetError::Invalid(format!(
                "cannot rename protected folder: {norm}"
            )));
        }
        let clean_name = sfs::validate_single_segment(new_name)?;
        let src = safe_path::resolve(&self.root, &norm)?;
        let mut index = sfs::lock_index(&self.index)?;
        let meta = fs::symlink_metadata(&src).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AssetError::NotFound(norm.clone())
            } else {
                AssetError::io(&src, &e)
            }
        })?;
        let parent = sfs::parent_rel(&norm);
        let new_rel = if parent.is_empty() {
            clean_name
        } else {
            format!("{parent}/{clean_name}")
        };
        if new_rel == norm {
            return Ok(new_rel);
        }
        let dest = safe_path::resolve(&self.root, &new_rel)?;
        if dest.symlink_metadata().is_ok() {
            return Err(AssetError::Exists(new_rel));
        }
        fs::rename(&src, &dest).map_err(|e| AssetError::io(&dest, &e))?;
        if meta.is_dir() {
            sfs::replace_path_prefix(&mut index.entries, &norm, &new_rel);
        } else if let Some(entry) = index.entries.iter_mut().find(|e| e.path == norm) {
            entry.path.clone_from(&new_rel);
        }
        sfs::save_index(&self.root, &index)?;
        Ok(new_rel)
    }

    /// Moves a file or folder into `dest_folder` and returns its new relative path.
    pub fn move_to(&self, rel: &str, dest_folder: &str) -> Result<String> {
        let norm = safe_path::normalize(rel)?;
        let dest_dir_norm = safe_path::normalize(dest_folder)?;
        if norm.is_empty() || sfs::is_top_folder(&norm) {
            return Err(AssetError::Invalid(format!(
                "cannot move protected folder: {norm}"
            )));
        }
        let src = safe_path::resolve(&self.root, &norm)?;
        let mut index = sfs::lock_index(&self.index)?;
        let meta = fs::symlink_metadata(&src).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AssetError::NotFound(norm.clone())
            } else {
                AssetError::io(&src, &e)
            }
        })?;
        let self_prefix = format!("{norm}/");
        if meta.is_dir() && (dest_dir_norm == norm || dest_dir_norm.starts_with(&self_prefix)) {
            return Err(AssetError::Invalid(format!(
                "cannot move folder '{norm}' into itself"
            )));
        }
        let name = sfs::base_rel(&norm);
        let new_rel = if dest_dir_norm.is_empty() {
            name.to_owned()
        } else {
            format!("{dest_dir_norm}/{name}")
        };
        if new_rel == norm {
            return Ok(new_rel);
        }
        let dest_dir = safe_path::resolve(&self.root, &dest_dir_norm)?;
        if dest_dir.is_file() {
            return Err(AssetError::Exists(dest_dir_norm));
        }
        let dest = safe_path::resolve(&self.root, &new_rel)?;
        if dest.symlink_metadata().is_ok() {
            return Err(AssetError::Exists(new_rel));
        }
        fs::create_dir_all(&dest_dir).map_err(|e| AssetError::io(&dest_dir, &e))?;
        fs::rename(&src, &dest).map_err(|e| AssetError::io(&dest, &e))?;
        sfs::replace_path_prefix(&mut index.entries, &norm, &new_rel);
        sfs::save_index(&self.root, &index)?;
        Ok(new_rel)
    }

    /// Deletes a file or folder recursively, removes affected index entries, and returns how many
    /// indexed files were removed.
    pub fn delete(&self, rel: &str) -> Result<usize> {
        let norm = safe_path::normalize(rel)?;
        if norm.is_empty() || sfs::is_top_folder(&norm) {
            return Err(AssetError::Invalid(format!(
                "cannot delete protected folder: {norm}"
            )));
        }
        let full = safe_path::resolve(&self.root, &norm)?;
        let mut index = sfs::lock_index(&self.index)?;
        let meta = fs::symlink_metadata(&full).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AssetError::NotFound(norm.clone())
            } else {
                AssetError::io(&full, &e)
            }
        })?;
        if meta.is_dir() {
            fs::remove_dir_all(&full).map_err(|e| AssetError::io(&full, &e))?;
        } else {
            fs::remove_file(&full).map_err(|e| AssetError::io(&full, &e))?;
        }
        let prefix = format!("{norm}/");
        let before = index.entries.len();
        index
            .entries
            .retain(|e| e.path != norm && !e.path.starts_with(&prefix));
        let removed = before.saturating_sub(index.entries.len());
        if removed > 0 {
            sfs::save_index(&self.root, &index)?;
        }
        Ok(removed)
    }
}
