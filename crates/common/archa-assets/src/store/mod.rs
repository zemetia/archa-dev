//! The asset store: indexed, deduplicated, safe-path-enforced library operations.

mod folders;
mod fs;
mod ops;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::error::{AssetError, Result};
use crate::layout;
use crate::model::{AssetEntry, AssetIndex, AssetKind, Origin};
use crate::safe_path;

/// Request to import a local file into the library.
#[derive(Debug, Clone)]
pub struct ImportRequest {
    pub source: PathBuf,
    pub folder: Option<String>,
    pub name: Option<String>,
    pub origin: Origin,
    pub source_label: Option<String>,
    pub max_bytes: Option<u64>,
}

impl ImportRequest {
    pub fn new(source: PathBuf, origin: Origin) -> Self {
        Self {
            source,
            folder: None,
            name: None,
            origin,
            source_label: None,
            max_bytes: None,
        }
    }
}

/// Filter applied to `list` and `search`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct Filter {
    pub kinds: Vec<AssetKind>,
    pub origin: Option<Origin>,
}

impl Filter {
    pub(super) fn matches(&self, entry: &AssetEntry) -> bool {
        if !self.kinds.is_empty() && !self.kinds.contains(&entry.kind) {
            return false;
        }
        if let Some(origin) = self.origin
            && entry.origin != origin
        {
            return false;
        }
        true
    }
}

/// Sort order for `list` and `search`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    #[default]
    NameAsc,
    NameDesc,
    Newest,
    Oldest,
    Largest,
    Smallest,
}

impl Sort {
    pub(super) fn apply(self, entries: &mut [AssetEntry]) {
        match self {
            Self::NameAsc => entries.sort_by(|a, b| a.path.cmp(&b.path)),
            Self::NameDesc => entries.sort_by(|a, b| b.path.cmp(&a.path)),
            Self::Newest => entries.sort_by(|a, b| {
                b.added_at
                    .cmp(&a.added_at)
                    .then_with(|| a.path.cmp(&b.path))
            }),
            Self::Oldest => entries.sort_by(|a, b| {
                a.added_at
                    .cmp(&b.added_at)
                    .then_with(|| a.path.cmp(&b.path))
            }),
            Self::Largest => {
                entries.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
            }
            Self::Smallest => {
                entries.sort_by(|a, b| a.size.cmp(&b.size).then_with(|| a.path.cmp(&b.path)));
            }
        }
    }
}

/// Folder tree node returned by [`AssetStore::tree`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct FolderNode {
    pub name: String,
    pub path: String,
    pub count: usize,
    pub children: Vec<FolderNode>,
}

/// Thread-safe asset library backed by a directory tree and `.index.json`.
pub struct AssetStore {
    pub(super) root: PathBuf,
    pub(super) index: Mutex<AssetIndex>,
}

impl AssetStore {
    /// Opens or initializes the library at `root`, creates top-level folders, loads `.index.json`,
    /// and reconciles the index with disk.
    pub fn open(root: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&root).map_err(|e| AssetError::io(&root, &e))?;
        for folder in layout::TOP_FOLDERS {
            let p = safe_path::resolve(&root, folder)?;
            std::fs::create_dir_all(&p).map_err(|e| AssetError::io(&p, &e))?;
        }
        let index = fs::load_index(&root)?;
        let store = Self {
            root,
            index: Mutex::new(index),
        };
        store.rescan()?;
        Ok(store)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Reconciles the index against files on disk, dropping missing entries and indexing new ones.
    pub fn rescan(&self) -> Result<()> {
        let mut index = fs::lock_index(&self.index)?;
        let before = index.entries.len();
        index
            .entries
            .retain(|entry| fs::file_exists_regular(&self.root, &entry.path));
        let mut changed = index.entries.len() != before;

        let mut disk_files = Vec::new();
        fs::scan_disk(&self.root, "", &mut disk_files)?;
        for rel in disk_files {
            if index.entries.iter().any(|e| e.path == rel) {
                continue;
            }
            let Ok(full) = safe_path::resolve(&self.root, &rel) else {
                continue;
            };
            let meta = std::fs::metadata(&full).map_err(|e| AssetError::io(&full, &e))?;
            let added_at = fs::mtime_secs(&meta);
            let source = fs::file_name_str(&full);
            let entry = fs::build_entry(
                &full,
                rel,
                Origin::Imported,
                source,
                added_at,
                None,
                Some(meta.len()),
            )?;
            index.entries.push(entry);
            changed = true;
        }

        if changed {
            fs::save_index(&self.root, &index)?;
        }
        Ok(())
    }

    /// Returns the index entry for a library-relative path.
    pub fn get(&self, rel: &str) -> Result<AssetEntry> {
        let norm = safe_path::normalize(rel)?;
        let index = fs::lock_index(&self.index)?;
        index
            .entries
            .iter()
            .find(|e| e.path == norm)
            .cloned()
            .ok_or(AssetError::NotFound(norm))
    }

    /// Lists indexed assets in `folder` (`""` = library root).
    pub fn list(
        &self,
        folder: &str,
        recursive: bool,
        filter: &Filter,
        sort: Sort,
    ) -> Result<Vec<AssetEntry>> {
        let norm = safe_path::normalize(folder)?;
        let prefix = if norm.is_empty() {
            String::new()
        } else {
            format!("{norm}/")
        };
        let index = fs::lock_index(&self.index)?;
        let mut out: Vec<AssetEntry> = index
            .entries
            .iter()
            .filter(|e| {
                let in_scope = if norm.is_empty() {
                    recursive || !e.path.contains('/')
                } else if recursive {
                    e.path.starts_with(&prefix)
                } else {
                    e.path
                        .strip_prefix(&prefix)
                        .is_some_and(|rest| !rest.contains('/'))
                };
                in_scope && filter.matches(e)
            })
            .cloned()
            .collect();
        sort.apply(&mut out);
        Ok(out)
    }

    /// Searches indexed assets by case-insensitive substring over `path` and `source`.
    pub fn search(&self, query: &str, filter: &Filter, sort: Sort) -> Vec<AssetEntry> {
        let Ok(index) = fs::lock_index(&self.index) else {
            return Vec::new();
        };
        let needle = query.to_ascii_lowercase();
        let mut out: Vec<AssetEntry> = index
            .entries
            .iter()
            .filter(|e| {
                if !filter.matches(e) {
                    return false;
                }
                if needle.is_empty() {
                    return true;
                }
                e.path.to_ascii_lowercase().contains(&needle)
                    || e.source
                        .as_deref()
                        .is_some_and(|s| s.to_ascii_lowercase().contains(&needle))
            })
            .cloned()
            .collect();
        sort.apply(&mut out);
        out
    }

    /// Returns the directory tree built from real folders on disk, with recursive indexed counts.
    pub fn tree(&self) -> Result<FolderNode> {
        let index = fs::lock_index(&self.index)?;
        build_tree_node(&self.root, "", "assets", &index.entries)
    }
}

fn build_tree_node(
    dir: &Path,
    rel_path: &str,
    name: &str,
    entries: &[AssetEntry],
) -> Result<FolderNode> {
    let mut children = Vec::new();
    let rd = std::fs::read_dir(dir).map_err(|e| AssetError::io(dir, &e))?;
    for item in rd {
        let item = item.map_err(|e| AssetError::io(dir, &e))?;
        let os_name = item.file_name();
        let Some(child_name) = os_name.to_str() else {
            continue;
        };
        if child_name.starts_with('.') {
            continue;
        }
        let ft = item
            .file_type()
            .map_err(|e| AssetError::io(&item.path(), &e))?;
        if ft.is_symlink() || !ft.is_dir() {
            continue;
        }
        let child_rel = if rel_path.is_empty() {
            child_name.to_owned()
        } else {
            format!("{rel_path}/{child_name}")
        };
        children.push(build_tree_node(
            &item.path(),
            &child_rel,
            child_name,
            entries,
        )?);
    }
    children.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(FolderNode {
        name: name.to_owned(),
        path: rel_path.to_owned(),
        count: fs::count_under(entries, rel_path),
        children,
    })
}
