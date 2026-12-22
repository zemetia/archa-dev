use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

use super::manifest::{
    PluginDownloadProgress, PluginFile, PluginManifest, PluginState, PluginStatus,
    builtin_manifests,
};
use crate::{ApiError, Result};

/// Directory for a specific plugin inside `<data_dir>/plugins/`.
#[must_use]
pub fn plugin_dir(plugins_root: &Path, plugin_id: &str) -> PathBuf {
    plugins_root.join(plugin_id)
}

/// Loads the installed `plugin.json` manifest if present.
#[must_use]
pub fn load_installed_manifest(plugins_root: &Path, plugin_id: &str) -> Option<PluginManifest> {
    let path = plugin_dir(plugins_root, plugin_id).join("plugin.json");
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Returns true if the plugin's manifest and required entrypoint binary exist on disk.
#[must_use]
pub fn is_plugin_installed(plugins_root: &Path, plugin_id: &str) -> bool {
    let Some(manifest) = load_installed_manifest(plugins_root, plugin_id) else {
        return false;
    };
    let dir = plugin_dir(plugins_root, plugin_id);
    dir.join(&manifest.entrypoint).is_file()
}

/// Lists all official plugins merged with their local installation status.
#[must_use]
pub fn list_plugins(plugins_root: &Path, base_url: &str) -> Vec<PluginStatus> {
    builtin_manifests(base_url)
        .into_iter()
        .map(|m| {
            let installed = load_installed_manifest(plugins_root, &m.id);
            let installed_version = installed
                .as_ref()
                .filter(|_| is_plugin_installed(plugins_root, &m.id))
                .map(|i| i.version.clone());
            let state = match &installed_version {
                None => PluginState::NotInstalled,
                Some(v) if v != &m.version => PluginState::UpdateAvailable,
                Some(_) => PluginState::Installed,
            };
            let total_required_bytes = m.files.iter().filter(|f| f.required).map(|f| f.bytes).sum();
            let total_optional_bytes = m
                .files
                .iter()
                .filter(|f| !f.required)
                .map(|f| f.bytes)
                .sum();
            PluginStatus {
                id: m.id,
                name: m.name,
                description: m.description,
                license: m.license,
                version: m.version,
                installed_version,
                state,
                total_required_bytes,
                total_optional_bytes,
                capabilities: m.capabilities,
                files: m.files,
            }
        })
        .collect()
}

/// Computes the lowercase hex SHA-256 checksum of a file.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)
        .map_err(|e| ApiError::Unsupported(format!("failed to read {}: {e}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0_u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| ApiError::Unsupported(format!("read error {}: {e}", path.display())))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Downloads a single file with HTTP `Range` resume support and SHA-256 verification.
fn download_file_resumable(
    file: &PluginFile,
    dest: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    if dest.is_file()
        && !file.sha256.is_empty()
        && sha256_file(dest).is_ok_and(|h| h == file.sha256)
    {
        let size = fs::metadata(dest).map_or(file.bytes, |m| m.len());
        progress(size, size);
        return Ok(());
    }

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            ApiError::Unsupported(format!("failed to create {}: {e}", parent.display()))
        })?;
    }

    let part = dest.with_extension("part");
    let existing = fs::metadata(&part).map_or(0_u64, |m| m.len());

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let mut req = agent.get(&file.url);
    if existing > 0 {
        req = req.header("Range", format!("bytes={existing}-"));
    }

    let resp = req
        .call()
        .map_err(|e| ApiError::Unsupported(format!("failed to download {}: {e}", file.path)))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(ApiError::Unsupported(format!(
            "HTTP {status} while downloading {}",
            file.path
        )));
    }

    let resumed = status == 206 && existing > 0;
    let mut received = if resumed { existing } else { 0 };
    let content_len = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(file.bytes);
    let total = if resumed {
        received.saturating_add(content_len)
    } else if content_len > 0 {
        content_len
    } else {
        file.bytes
    };

    let mut out = if resumed {
        OpenOptions::new().append(true).open(&part)
    } else {
        File::create(&part)
    }
    .map_err(|e| ApiError::Unsupported(format!("failed to open {}: {e}", part.display())))?;

    progress(received, total);
    let mut reader = resp.into_body().into_reader();
    let mut buf = vec![0_u8; 64 * 1024];
    let mut last_report = received;

    loop {
        let n = reader.read(&mut buf).map_err(|e| {
            ApiError::Unsupported(format!("download interrupted for {}: {e}", file.path))
        })?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| {
            ApiError::Unsupported(format!("failed to write {}: {e}", part.display()))
        })?;
        received = received.saturating_add(n as u64);
        if received.saturating_sub(last_report) >= 512 * 1024 {
            last_report = received;
            progress(received, total);
        }
    }
    out.flush()
        .map_err(|e| ApiError::Unsupported(format!("failed to flush {}: {e}", part.display())))?;
    drop(out);

    if !file.sha256.is_empty() {
        let actual = sha256_file(&part)?;
        if actual != file.sha256 {
            let _ = fs::remove_file(&part);
            return Err(ApiError::Unsupported(format!(
                "checksum mismatch for {}: expected {}, got {actual}",
                file.path, file.sha256
            )));
        }
    }

    fs::rename(&part, dest).map_err(|e| {
        ApiError::Unsupported(format!("failed to finalize {}: {e}", dest.display()))
    })?;
    progress(total, total);
    Ok(())
}

/// Installs (or updates) a plugin manifest into `<plugins_root>/<id>/`.
pub fn install_plugin(
    plugins_root: &Path,
    manifest: &PluginManifest,
    include_optional: bool,
    on_progress: &mut dyn FnMut(PluginDownloadProgress),
) -> Result<PluginManifest> {
    let dir = plugin_dir(plugins_root, &manifest.id);
    fs::create_dir_all(&dir)
        .map_err(|e| ApiError::Unsupported(format!("failed to create {}: {e}", dir.display())))?;

    let selected: Vec<&PluginFile> = manifest
        .files
        .iter()
        .filter(|f| f.required || include_optional)
        .collect();
    let overall_total: u64 = selected.iter().map(|f| f.bytes).sum();
    let mut completed_bytes: u64 = 0;

    for (idx, file) in selected.iter().enumerate() {
        let dest = dir.join(&file.path);
        let mut last_file_received = 0_u64;
        download_file_resumable(file, &dest, &mut |received, total| {
            last_file_received = received;
            on_progress(PluginDownloadProgress {
                plugin_id: manifest.id.clone(),
                file_path: file.path.clone(),
                file_index: idx,
                file_count: selected.len(),
                received,
                total,
                overall_received: completed_bytes.saturating_add(received),
                overall_total: overall_total.max(completed_bytes.saturating_add(total)),
            });
        })?;
        completed_bytes = completed_bytes.saturating_add(file.bytes.max(last_file_received));
    }

    let manifest_json = serde_json::to_string_pretty(manifest)?;
    fs::write(dir.join("plugin.json"), manifest_json).map_err(|e| {
        ApiError::Unsupported(format!("failed to write installed plugin.json: {e}"))
    })?;
    Ok(manifest.clone())
}

/// Removes an installed plugin directory from `<plugins_root>/<plugin_id>/`.
pub fn uninstall_plugin(plugins_root: &Path, plugin_id: &str) -> Result<bool> {
    let dir = plugin_dir(plugins_root, plugin_id);
    if !dir.exists() {
        return Ok(false);
    }
    fs::remove_dir_all(&dir)
        .map_err(|e| ApiError::Unsupported(format!("failed to uninstall {plugin_id}: {e}")))?;
    Ok(true)
}
