//! Moves legacy video exports and copies cached video pictures into an [`AssetStore`].

use std::fs;
use std::path::Path;

use crate::error::Result;
use crate::model::Origin;
use crate::safe_path;
use crate::store::{AssetStore, ImportRequest};

/// Summary of what [`migrate_legacy`] moved, copied, or skipped.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MigrationReport {
    pub moved_exports: usize,
    pub copied_pictures: usize,
    pub skipped: usize,
}

/// Migrates pre-library files from `data_dir` into `store` without losing data.
///
/// - Regular files in `<data_dir>/exports/video` are moved into `<root>/generated/video`.
/// - Images in `<data_dir>/cache/video/<project-id>/assets/*` are copied (never moved or deleted).
///
/// Safe to run repeatedly: duplicates are skipped and per-file errors do not abort migration.
pub fn migrate_legacy(data_dir: &Path, store: &AssetStore) -> Result<MigrationReport> {
    let mut report = MigrationReport::default();
    migrate_exports(&data_dir.join("exports").join("video"), store, &mut report);
    migrate_pictures(&data_dir.join("cache").join("video"), store, &mut report);
    Ok(report)
}

fn migrate_exports(exports_dir: &Path, store: &AssetStore, report: &mut MigrationReport) {
    let Ok(entries) = fs::read_dir(exports_dir) else {
        return;
    };
    let dest_dir = store.root().join("generated").join("video");
    if fs::create_dir_all(&dest_dir).is_err() {
        return;
    }

    for item in entries {
        let Ok(item) = item else {
            report.skipped += 1;
            continue;
        };
        let src = item.path();
        let Ok(meta) = fs::symlink_metadata(&src) else {
            report.skipped += 1;
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let Some(orig_name) = src.file_name().and_then(|n| n.to_str()) else {
            report.skipped += 1;
            continue;
        };

        let target_name = pick_free_name(&dest_dir, orig_name);
        let dest = dest_dir.join(&target_name);
        if move_file(&src, &dest).is_err() {
            report.skipped += 1;
            continue;
        }
        let rel = format!("generated/video/{target_name}");
        if store
            .register_existing(&rel, Origin::Exported, Some(orig_name.to_owned()))
            .is_ok()
        {
            report.moved_exports += 1;
        } else {
            report.skipped += 1;
        }
    }

    if let Ok(mut remaining) = fs::read_dir(exports_dir)
        && remaining.next().is_none()
    {
        let _ = fs::remove_dir(exports_dir);
    }
}

fn migrate_pictures(cache_dir: &Path, store: &AssetStore, report: &mut MigrationReport) {
    let Ok(projects) = fs::read_dir(cache_dir) else {
        return;
    };
    for project in projects {
        let Ok(project) = project else {
            continue;
        };
        let Ok(ft) = project.file_type() else {
            continue;
        };
        if !ft.is_dir() || ft.is_symlink() {
            continue;
        }
        let Some(project_id) = project.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let assets_dir = project.path().join("assets");
        let Ok(files) = fs::read_dir(&assets_dir) else {
            continue;
        };
        for item in files {
            let Ok(item) = item else {
                report.skipped += 1;
                continue;
            };
            let src = item.path();
            let Ok(meta) = fs::symlink_metadata(&src) else {
                report.skipped += 1;
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_file() {
                continue;
            }
            if !is_picture_ext(&src) {
                continue;
            }
            let mut req = ImportRequest::new(src, Origin::Imported);
            req.source_label = Some(format!("video {project_id}"));
            match store.import_checked(req) {
                Ok((_, true)) => report.copied_pictures += 1,
                Ok((_, false)) | Err(_) => report.skipped += 1,
            }
        }
    }
}

fn is_picture_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp"
            )
        })
}

fn pick_free_name(dir: &Path, desired: &str) -> String {
    let clean = safe_path::sanitize_name(desired);
    if !dir.join(&clean).exists() {
        return clean;
    }
    let (stem, ext) = match clean.rfind('.') {
        Some(idx) if idx > 0 => (&clean[..idx], &clean[idx..]),
        _ => (clean.as_str(), ""),
    };
    let mut n: u32 = 2;
    loop {
        let candidate = format!("{stem}-{n}{ext}");
        if !dir.join(&candidate).exists() {
            return candidate;
        }
        n = n.saturating_add(1);
    }
}

fn move_file(src: &Path, dest: &Path) -> std::io::Result<()> {
    if fs::rename(src, dest).is_ok() {
        return Ok(());
    }
    fs::copy(src, dest)?;
    fs::remove_file(src)
}
