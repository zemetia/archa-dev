//! Asset library on the application API: one folder tree under `<data dir>/assets` (see ADR-0009).
//! Thin wrappers over `archa-assets` plus the parts that need other domains (downloads, usage in videos).

mod download;
mod relink;
mod thumb;
pub(crate) mod tools;

use std::path::{Path, PathBuf};

use archa_assets::migrate::migrate_legacy;
use archa_assets::{AssetEntry, AssetStore, Filter, FolderNode, ImportRequest, Origin, Sort};

pub use relink::AssetRelocation;

use crate::{Api, Result};

/// Assets an [`Api`] owns. Without a data dir (tests) a private temp folder is used.
pub struct AssetRuntime {
    pub(crate) store: AssetStore,
}

impl AssetRuntime {
    pub(crate) fn open(data_dir: Option<&Path>) -> Result<Self> {
        let base = data_dir.map_or_else(
            || {
                std::env::temp_dir().join(format!(
                    "archadev-assets-{}",
                    archa_video::VideoStore::new_id()
                ))
            },
            Path::to_path_buf,
        );
        let store = AssetStore::open(base.join("assets"))?;
        // Best effort: a file that cannot move is left where it is and counted as skipped.
        let _ = migrate_legacy(&base, &store);
        Ok(Self { store })
    }
}

/// A project that uses an asset (shown before a delete).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AssetUse {
    pub video_id: String,
    pub video_name: String,
}

/// What the explorer asks for: a folder (optionally with everything below it) or a text search, filtered and sorted.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[cfg_attr(feature = "ts", derive(serde::Serialize, ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase", default)]
pub struct AssetQuery {
    pub folder: String,
    pub recursive: bool,
    pub text: String,
    pub filter: Filter,
    pub sort: Sort,
}

impl Api {
    /// One call for the explorer: a search when `text` is set, otherwise the folder listing.
    pub fn asset_query(&self, q: &AssetQuery) -> Result<Vec<AssetEntry>> {
        if q.text.trim().is_empty() {
            self.asset_list(&q.folder, q.recursive, &q.filter, q.sort)
        } else {
            Ok(self.asset_search(&q.text, &q.filter, q.sort))
        }
    }

    pub fn asset_tree(&self) -> Result<FolderNode> {
        Ok(self.assets.store.tree()?)
    }

    pub fn asset_list(
        &self,
        folder: &str,
        recursive: bool,
        filter: &Filter,
        sort: Sort,
    ) -> Result<Vec<AssetEntry>> {
        Ok(self.assets.store.list(folder, recursive, filter, sort)?)
    }

    pub fn asset_search(&self, query: &str, filter: &Filter, sort: Sort) -> Vec<AssetEntry> {
        self.assets.store.search(query, filter, sort)
    }

    pub fn asset_get(&self, rel: &str) -> Result<AssetEntry> {
        Ok(self.assets.store.get(rel)?)
    }

    pub fn asset_mkdir(&self, rel: &str) -> Result<()> {
        Ok(self.assets.store.mkdir(rel)?)
    }

    /// Renames a file or folder and points the video projects that used it at the new path.
    pub fn asset_rename(&self, rel: &str, new_name: &str) -> Result<AssetRelocation> {
        let old = archa_assets::safe_path::normalize(rel)?;
        let path = self.assets.store.rename(rel, new_name)?;
        let videos = self.relink_videos(&old, &path)?;
        Ok(AssetRelocation { path, videos })
    }

    /// Moves a file or folder and points the video projects that used it at the new path.
    pub fn asset_move(&self, rel: &str, dest_folder: &str) -> Result<AssetRelocation> {
        let old = archa_assets::safe_path::normalize(rel)?;
        let path = self.assets.store.move_to(rel, dest_folder)?;
        let videos = self.relink_videos(&old, &path)?;
        Ok(AssetRelocation { path, videos })
    }

    pub fn asset_delete(&self, rel: &str) -> Result<usize> {
        Ok(self.assets.store.delete(rel)?)
    }

    /// Copies a file from the computer into the library (deduplicated by content).
    pub fn asset_import(
        &self,
        source: &Path,
        folder: Option<&str>,
        name: Option<&str>,
        origin: Origin,
    ) -> Result<AssetEntry> {
        let mut req = ImportRequest::new(source.to_path_buf(), origin);
        req.folder = folder.map(str::to_owned);
        req.name = name.map(str::to_owned);
        req.max_bytes = Some(download::MAX_ASSET_BYTES);
        Ok(self.assets.store.import(req)?)
    }

    /// Absolute path of a library file (for "open in Explorer" and previews); checked against the library root.
    pub fn asset_abs_path(&self, rel: &str) -> Result<PathBuf> {
        let entry_path = archa_assets::safe_path::resolve(self.assets.store.root(), rel)?;
        Ok(entry_path)
    }

    /// Bytes of a library file for previews (capped so a huge video never crosses IPC).
    pub fn asset_read(&self, rel: &str, max_bytes: u64) -> Result<Vec<u8>> {
        let path = self.asset_abs_path(rel)?;
        let meta = std::fs::metadata(&path).map_err(|e| archa_assets::AssetError::io(&path, &e))?;
        if meta.len() > max_bytes {
            return Err(crate::ApiError::Unsupported(format!(
                "file is larger than {} MB; open it in the file explorer instead",
                max_bytes / (1024 * 1024)
            )));
        }
        Ok(std::fs::read(&path).map_err(|e| archa_assets::AssetError::io(&path, &e))?)
    }

    /// Video projects that reference `rel` in a shot's `assets`.
    pub fn asset_usage(&self, rel: &str) -> Result<Vec<AssetUse>> {
        let folder_prefix = format!("{}/", rel.trim_end_matches('/'));
        let mut used = Vec::new();
        for summary in self.video_list()? {
            let project = self.video_get(&summary.id)?;
            let matches = |file: &str| file == rel || file.starts_with(&folder_prefix);
            let hit = project
                .spec
                .shots
                .iter()
                .flat_map(|s| &s.assets)
                .any(|a| matches(&a.file))
                || project
                    .spec
                    .tracks
                    .iter()
                    .flat_map(|t| &t.clips)
                    .filter_map(|c| c.asset_path.as_deref())
                    .any(matches);
            if hit {
                used.push(AssetUse {
                    video_id: summary.id,
                    video_name: summary.name,
                });
            }
        }
        Ok(used)
    }

    /// Adds a file an export just wrote inside the library to the index.
    pub(crate) fn asset_register_export(&self, file: &Path) {
        let Ok(rel) = file.strip_prefix(self.assets.store.root()) else {
            return;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let _ = self.assets.store.register_existing(
            &rel,
            Origin::Exported,
            Some("video export".to_owned()),
        );
    }
}
