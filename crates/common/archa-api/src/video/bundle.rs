//! Portable `.archavideo` bundle export/import (zip: `manifest.json`, `project.json`, `assets/...`).

use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use archa_assets::Origin;
use archa_video::{VideoProject, VideoStore};
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{Api, ApiError, Result};

const BUNDLE_EXT: &str = "archavideo";
const BUNDLE_FORMAT: &str = "archavideo";
const BUNDLE_VERSION: u32 = 1;
const MANIFEST_ENTRY: &str = "manifest.json";
const PROJECT_ENTRY: &str = "project.json";
const ASSETS_PREFIX: &str = "assets/";
const MAX_ENTRIES: usize = 2000;
const MAX_ENTRY_BYTES: u64 = 512 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_PROJECT_BYTES: u64 = 32 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// Summary returned after writing a `.archavideo` bundle.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct BundleSummary {
    pub path: String,
    pub bytes: u64,
    pub assets: u32,
    pub missing: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundleManifest {
    format: String,
    version: u32,
    name: String,
    exported_at: u64,
    assets: u32,
}

struct TempFileGuard {
    path: PathBuf,
    active: bool,
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = fs::remove_file(&self.path);
        }
    }
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn bundle_err(msg: impl Into<String>) -> ApiError {
    ApiError::Unsupported(msg.into())
}

fn io_err(path: &Path, err: &io::Error) -> ApiError {
    bundle_err(format!("{}: {err}", path.display()))
}

fn zip_err(err: &zip::result::ZipError) -> ApiError {
    bundle_err(format!("invalid bundle archive: {err}"))
}

fn collect_used_assets(project: &VideoProject) -> BTreeSet<String> {
    let mut used = BTreeSet::new();
    for rel in project
        .spec
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .filter_map(|c| c.asset_path.as_deref())
        .chain(
            project
                .spec
                .shots
                .iter()
                .flat_map(|s| &s.assets)
                .map(|a| a.file.as_str()),
        )
    {
        if rel.contains('/') {
            used.insert(rel.to_owned());
        }
    }
    used
}

fn check_entry_name(name: &str, is_dir: bool) -> Result<()> {
    let bad = || {
        bundle_err(format!(
            "the bundle contains a path that is not allowed \"{name}\""
        ))
    };
    if name.starts_with('/') || name.contains(['\\', ':', '\0']) {
        return Err(bad());
    }
    let trimmed = if is_dir {
        name.strip_suffix('/').unwrap_or(name)
    } else {
        name
    };
    if trimmed.is_empty()
        || trimmed
            .split('/')
            .any(|seg| seg.is_empty() || seg == ".." || seg == ".")
    {
        return Err(bad());
    }
    Ok(())
}

fn copy_bounded<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    max_entry: u64,
    total: &mut u64,
    label: &str,
) -> Result<u64> {
    let mut buf = vec![0u8; 64 * 1024];
    let mut written: u64 = 0;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| bundle_err(format!("could not read {label} from bundle: {e}")))?;
        if n == 0 {
            break;
        }
        let chunk = n as u64;
        written = written.saturating_add(chunk);
        if written > max_entry {
            return Err(bundle_err(format!(
                "bundle entry \"{label}\" exceeds {} MB",
                max_entry / (1024 * 1024)
            )));
        }
        *total = total.saturating_add(chunk);
        if *total > MAX_TOTAL_BYTES {
            return Err(bundle_err(format!(
                "bundle exceeds {} GB uncompressed",
                MAX_TOTAL_BYTES / (1024 * 1024 * 1024)
            )));
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| bundle_err(format!("could not extract {label}: {e}")))?;
    }
    Ok(written)
}

fn read_entry_bytes<R: Read + io::Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    max_entry: u64,
    total: &mut u64,
) -> Result<Vec<u8>> {
    let mut entry = archive.by_name(name).map_err(|_| {
        if name == MANIFEST_ENTRY {
            bundle_err("this is not an ArchaDev video bundle (missing manifest.json)")
        } else {
            bundle_err(format!("bundle is missing {name}"))
        }
    })?;
    let mut out = Vec::new();
    copy_bounded(&mut entry, &mut out, max_entry, total, name)?;
    Ok(out)
}

fn remap_assets(project: &mut VideoProject, remap: &HashMap<String, String>) {
    if remap.is_empty() {
        return;
    }
    for clip in project.spec.tracks.iter_mut().flat_map(|t| &mut t.clips) {
        if let Some(p) = clip.asset_path.as_mut()
            && let Some(new_path) = remap.get(p.as_str())
        {
            *p = new_path.clone();
        }
    }
    for asset in project.spec.shots.iter_mut().flat_map(|s| &mut s.assets) {
        if let Some(new_path) = remap.get(asset.file.as_str()) {
            asset.file = new_path.clone();
        }
    }
}

impl Api {
    /// Writes a portable `.archavideo` bundle containing the project and the library assets it uses.
    pub fn video_export_bundle(&self, id: &str, path: &Path) -> Result<BundleSummary> {
        let project = self.video_get(id)?;
        let target = if path.extension().is_none() {
            path.with_extension(BUNDLE_EXT)
        } else {
            path.to_path_buf()
        };
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|e| io_err(parent, &e))?;

        let mut found = Vec::new();
        let mut missing = Vec::new();
        for rel in collect_used_assets(&project) {
            match self.asset_abs_path(&rel) {
                Ok(abs) if abs.is_file() => found.push((rel, abs)),
                _ => missing.push(rel),
            }
        }
        let asset_count = u32::try_from(found.len()).unwrap_or(u32::MAX);
        let exported_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let manifest = BundleManifest {
            format: BUNDLE_FORMAT.to_owned(),
            version: BUNDLE_VERSION,
            name: project.spec.name.clone(),
            exported_at,
            assets: asset_count,
        };
        let manifest_bytes = serde_json::to_vec(&manifest)?;
        let project_bytes = serde_json::to_vec(&project)?;

        let stem = target.file_name().and_then(|n| n.to_str()).unwrap_or("b");
        let tmp_path = parent.join(format!(".{stem}.{}.tmp", VideoStore::new_id()));
        let mut guard = TempFileGuard {
            path: tmp_path.clone(),
            active: true,
        };
        let tmp_file = File::create(&tmp_path).map_err(|e| io_err(&tmp_path, &e))?;
        let mut zip = ZipWriter::new(tmp_file);
        let json_opts =
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let asset_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);

        zip.start_file(MANIFEST_ENTRY, json_opts)
            .map_err(|e| zip_err(&e))?;
        zip.write_all(&manifest_bytes)
            .map_err(|e| io_err(&tmp_path, &e))?;
        zip.start_file(PROJECT_ENTRY, json_opts)
            .map_err(|e| zip_err(&e))?;
        zip.write_all(&project_bytes)
            .map_err(|e| io_err(&tmp_path, &e))?;
        for (rel, abs) in &found {
            zip.start_file(format!("{ASSETS_PREFIX}{rel}"), asset_opts)
                .map_err(|e| zip_err(&e))?;
            let mut src = File::open(abs).map_err(|e| io_err(abs, &e))?;
            io::copy(&mut src, &mut zip).map_err(|e| io_err(abs, &e))?;
        }
        let file = zip.finish().map_err(|e| zip_err(&e))?;
        file.sync_all().map_err(|e| io_err(&tmp_path, &e))?;
        drop(file);
        fs::rename(&tmp_path, &target).map_err(|e| io_err(&target, &e))?;
        guard.active = false;

        let bytes = fs::metadata(&target)
            .map_err(|e| io_err(&target, &e))?
            .len();
        Ok(BundleSummary {
            path: target.display().to_string(),
            bytes,
            assets: asset_count,
            missing,
        })
    }

    /// Imports an untrusted `.archavideo` bundle into a new project with a fresh id.
    pub fn video_import_bundle(&self, path: &Path) -> Result<VideoProject> {
        let file = File::open(path).map_err(|e| io_err(path, &e))?;
        let mut archive = ZipArchive::new(file).map_err(|e| zip_err(&e))?;
        if archive.len() > MAX_ENTRIES {
            return Err(bundle_err(format!(
                "bundle has too many entries ({}, max {MAX_ENTRIES})",
                archive.len()
            )));
        }
        for idx in 0..archive.len() {
            let entry = archive.by_index(idx).map_err(|e| zip_err(&e))?;
            let name = entry.name().map_err(|e| zip_err(&e))?;
            check_entry_name(&name, entry.is_dir())?;
        }

        let mut total_bytes: u64 = 0;
        let manifest_bytes = read_entry_bytes(
            &mut archive,
            MANIFEST_ENTRY,
            MAX_MANIFEST_BYTES,
            &mut total_bytes,
        )?;
        let manifest: BundleManifest = serde_json::from_slice(&manifest_bytes)
            .map_err(|_| bundle_err("this is not an ArchaDev video bundle"))?;
        if manifest.format != BUNDLE_FORMAT {
            return Err(bundle_err("this is not an ArchaDev video bundle"));
        }
        if manifest.version > BUNDLE_VERSION {
            return Err(bundle_err("this bundle was made by a newer ArchaDev"));
        }
        let project_bytes = read_entry_bytes(
            &mut archive,
            PROJECT_ENTRY,
            MAX_PROJECT_BYTES,
            &mut total_bytes,
        )?;
        let mut project: VideoProject = serde_json::from_slice(&project_bytes)
            .map_err(|e| bundle_err(format!("bundle project.json is invalid: {e}")))?;

        let tmp_dir =
            std::env::temp_dir().join(format!("archadev-bundle-{}", VideoStore::new_id()));
        fs::create_dir_all(&tmp_dir).map_err(|e| io_err(&tmp_dir, &e))?;
        let _dir_guard = TempDirGuard(tmp_dir.clone());

        let mut extracted = Vec::new();
        for idx in 0..archive.len() {
            let mut entry = archive.by_index(idx).map_err(|e| zip_err(&e))?;
            if entry.is_dir() {
                continue;
            }
            let rel = match entry
                .name()
                .map_err(|e| zip_err(&e))?
                .strip_prefix(ASSETS_PREFIX)
            {
                Some(r) => r.to_owned(),
                None => continue,
            };
            let tmp_file = tmp_dir.join(format!("a-{idx}"));
            let mut out = File::create(&tmp_file).map_err(|e| io_err(&tmp_file, &e))?;
            copy_bounded(
                &mut entry,
                &mut out,
                MAX_ENTRY_BYTES,
                &mut total_bytes,
                &rel,
            )?;
            out.flush().map_err(|e| io_err(&tmp_file, &e))?;
            extracted.push((rel, tmp_file));
        }

        let mut remap = HashMap::new();
        for (rel, tmp_file) in extracted {
            let (folder, file_name) = match rel.rsplit_once('/') {
                Some((f, n)) => (Some(f), Some(n)),
                None => (None, Some(rel.as_str())),
            };
            let entry = self.asset_import(&tmp_file, folder, file_name, Origin::Imported)?;
            if entry.path != rel {
                remap.insert(rel, entry.path);
            }
        }
        remap_assets(&mut project, &remap);
        project.spec.id = VideoStore::new_id();
        if self
            .video_list()?
            .iter()
            .any(|s| s.name == project.spec.name)
        {
            project.spec.name = format!("{} (imported)", project.spec.name);
        }
        self.video_save(&project)?;
        Ok(project)
    }
}
