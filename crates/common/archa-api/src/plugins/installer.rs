use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

use super::manifest::{
    PluginDownloadProgress, PluginFile, PluginManifest, PluginState, PluginStatus,
    builtin_manifests, is_valid_sha256_hex,
};
use crate::{ApiError, Result};

/// Directory for a specific plugin inside `<data_dir>/plugins/`.
#[must_use]
pub fn plugin_dir(plugins_root: &Path, plugin_id: &str) -> PathBuf {
    plugins_root.join(plugin_id)
}

/// Strictly validates a plugin id: `[a-z0-9][a-z0-9_-]*`, at most 64 chars. This rejects empty
/// ids, `.`/`..`, path separators, drive prefixes, absolute paths and NUL bytes.
pub fn validate_plugin_id(plugin_id: &str) -> Result<()> {
    let mut chars = plugin_id.chars();
    let ok = plugin_id.len() <= 64
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(ApiError::Unsupported(format!(
            "invalid plugin id {plugin_id:?}"
        )))
    }
}

/// [`plugin_dir`] after validating `plugin_id`.
pub fn checked_plugin_dir(plugins_root: &Path, plugin_id: &str) -> Result<PathBuf> {
    validate_plugin_id(plugin_id)?;
    Ok(plugin_dir(plugins_root, plugin_id))
}

/// Rejects manifest file paths that could escape the plugin directory.
fn validate_file_path(path: &str) -> Result<()> {
    let p = Path::new(path);
    let ok = !path.is_empty()
        && !path.contains(['\0', ':', '\\'])
        && !p.is_absolute()
        && p.components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
    if ok {
        Ok(())
    } else {
        Err(ApiError::Unsupported(format!(
            "invalid plugin file path {path:?}"
        )))
    }
}

/// Constant-time (length-independent early exit only) comparison of two hex digests.
fn digest_eq(expected: &str, actual: &str) -> bool {
    let (a, b) = (expected.to_ascii_lowercase(), actual.to_ascii_lowercase());
    if a.len() != b.len() {
        return false;
    }
    a.bytes()
        .zip(b.bytes())
        .fold(0_u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

/// Loads the installed `plugin.json` manifest if present.
#[must_use]
pub fn load_installed_manifest(plugins_root: &Path, plugin_id: &str) -> Option<PluginManifest> {
    let path = checked_plugin_dir(plugins_root, plugin_id)
        .ok()?
        .join("plugin.json");
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Returns true if the plugin's manifest and required entrypoint binary exist on disk.
#[must_use]
pub fn is_plugin_installed(plugins_root: &Path, plugin_id: &str) -> bool {
    let Some(manifest) = load_installed_manifest(plugins_root, plugin_id) else {
        return false;
    };
    let Ok(dir) = checked_plugin_dir(plugins_root, plugin_id) else {
        return false;
    };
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

/// Verifies the downloaded `.part` file against the manifest digest; deletes it on any failure.
fn verify_part(file: &PluginFile, part: &Path) -> Result<()> {
    let actual = match sha256_file(part) {
        Ok(h) => h,
        Err(e) => {
            let _ = fs::remove_file(part);
            return Err(e);
        }
    };
    if !digest_eq(&file.sha256, &actual) {
        let _ = fs::remove_file(part);
        return Err(ApiError::Unsupported(format!(
            "checksum mismatch for {}: expected {}, got {actual}",
            file.path, file.sha256
        )));
    }
    Ok(())
}

/// Downloads a single file with HTTP `Range` resume support and SHA-256 verification.
fn download_file_resumable(
    file: &PluginFile,
    dest: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    if !is_valid_sha256_hex(&file.sha256) {
        return Err(ApiError::Unsupported(format!(
            "refusing to download {}: missing or malformed sha256",
            file.path
        )));
    }
    if dest.is_file() && sha256_file(dest).is_ok_and(|h| digest_eq(&file.sha256, &h)) {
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

    verify_part(file, &part)?;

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
    let dir = checked_plugin_dir(plugins_root, &manifest.id)?;

    // Fail closed before touching the disk: every file we will fetch needs a valid digest.
    let selected: Vec<&PluginFile> = manifest
        .files
        .iter()
        .filter(|f| f.required || include_optional)
        .collect();
    for f in &selected {
        validate_file_path(&f.path)?;
        if !is_valid_sha256_hex(&f.sha256) {
            return Err(ApiError::Unsupported(format!(
                "refusing to install {}: file {} has a missing or malformed sha256",
                manifest.id, f.path
            )));
        }
    }

    fs::create_dir_all(&dir)
        .map_err(|e| ApiError::Unsupported(format!("failed to create {}: {e}", dir.display())))?;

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
///
/// The id is validated and the resolved directory must be a direct child of the canonical
/// plugins root (symlinks/junctions pointing elsewhere are refused).
pub fn uninstall_plugin(plugins_root: &Path, plugin_id: &str) -> Result<bool> {
    let dir = checked_plugin_dir(plugins_root, plugin_id)?;
    if fs::symlink_metadata(&dir).is_err() {
        return Ok(false);
    }
    let root = fs::canonicalize(plugins_root)
        .map_err(|e| ApiError::Unsupported(format!("plugins root unavailable: {e}")))?;
    let real = fs::canonicalize(&dir)
        .map_err(|e| ApiError::Unsupported(format!("failed to resolve {plugin_id}: {e}")))?;
    if real.parent() != Some(root.as_path()) || real.file_name() != dir.file_name() {
        return Err(ApiError::Unsupported(format!(
            "refusing to uninstall {plugin_id}: path escapes the plugins root"
        )));
    }
    fs::remove_dir_all(&real)
        .map_err(|e| ApiError::Unsupported(format!("failed to uninstall {plugin_id}: {e}")))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::{net::TcpListener, thread};

    use super::*;
    use crate::plugins::manifest::{PluginCapabilities, PluginFileKind};

    const BODY: &[u8] = b"fake-plugin-binary";

    fn serve_once(body: &'static [u8]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut buf = [0_u8; 2048];
                let _ = s.read(&mut buf);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(body);
            }
        });
        format!("http://127.0.0.1:{port}/a.exe")
    }

    fn manifest(sha256: &str, url: String) -> PluginManifest {
        PluginManifest {
            id: "demo".to_owned(),
            version: "1".to_owned(),
            name: "Demo".to_owned(),
            description: String::new(),
            license: "MIT".to_owned(),
            homepage: String::new(),
            platform: "windows-x86_64".to_owned(),
            entrypoint: "bin/a.exe".to_owned(),
            runtime_lib: None,
            capabilities: PluginCapabilities::default(),
            files: vec![PluginFile {
                path: "bin/a.exe".to_owned(),
                url,
                bytes: BODY.len() as u64,
                sha256: sha256.to_owned(),
                kind: PluginFileKind::Binary,
                required: true,
                description: String::new(),
            }],
        }
    }

    fn body_sha() -> String {
        let mut h = Sha256::new();
        h.update(BODY);
        format!("{:x}", h.finalize())
    }

    fn leftover_files(root: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    out.push(p);
                }
            }
        }
        out
    }

    #[test]
    fn install_rejects_empty_or_malformed_sha256_without_downloading() {
        for bad in ["", "abc", &"z".repeat(64), &"a".repeat(65)] {
            let dir = tempfile::tempdir().unwrap();
            // Unreachable URL: the preflight must fail before any network access.
            let m = manifest(bad, "http://127.0.0.1:1/a.exe".to_owned());
            let err = install_plugin(dir.path(), &m, false, &mut |_| {}).unwrap_err();
            assert!(err.to_string().contains("sha256"), "{bad}: {err}");
            assert_eq!(leftover_files(dir.path()), Vec::<PathBuf>::new());
            assert!(!dir.path().join("demo").exists());
        }
    }

    #[test]
    fn install_rejects_checksum_mismatch_and_cleans_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let m = manifest(&"0".repeat(64), serve_once(BODY));
        let err = install_plugin(dir.path(), &m, false, &mut |_| {}).unwrap_err();
        assert!(err.to_string().contains("checksum mismatch"), "{err}");
        assert!(
            leftover_files(dir.path()).is_empty(),
            "no exe/part/manifest may remain"
        );
    }

    #[test]
    fn install_succeeds_when_sha256_matches() {
        let dir = tempfile::tempdir().unwrap();
        let m = manifest(&body_sha().to_ascii_uppercase(), serve_once(BODY));
        install_plugin(dir.path(), &m, false, &mut |_| {}).unwrap();
        assert_eq!(fs::read(dir.path().join("demo/bin/a.exe")).unwrap(), BODY);
        assert!(dir.path().join("demo/plugin.json").is_file());
        assert!(!dir.path().join("demo/bin/a.part").exists());
    }

    #[test]
    fn install_rejects_bad_ids_and_escaping_file_paths() {
        let dir = tempfile::tempdir().unwrap();
        let mut m = manifest(&body_sha(), "http://127.0.0.1:1/a".to_owned());
        m.id = "../evil".to_owned();
        assert!(install_plugin(dir.path(), &m, false, &mut |_| {}).is_err());
        let mut m = manifest(&body_sha(), "http://127.0.0.1:1/a".to_owned());
        for p in ["../x.exe", "/abs.exe", "C:\\x.exe", "a\\..\\b", ""] {
            m.files[0].path = p.to_owned();
            assert!(
                install_plugin(dir.path(), &m, false, &mut |_| {}).is_err(),
                "{p}"
            );
        }
    }

    #[test]
    fn builtin_manifests_without_digests_cannot_install_yet() {
        let dir = tempfile::tempdir().unwrap();
        for m in builtin_manifests("https://example.invalid") {
            for f in m.files.iter().filter(|f| f.required) {
                // Either a real digest is pinned, or install must fail closed.
                if !is_valid_sha256_hex(&f.sha256) {
                    assert!(install_plugin(dir.path(), &m, false, &mut |_| {}).is_err());
                }
            }
        }
        assert_eq!(leftover_files(dir.path()), Vec::<PathBuf>::new());
    }

    #[test]
    fn uninstall_rejects_traversal_and_bad_ids() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("plugins");
        fs::create_dir_all(root.join("good")).unwrap();
        let outside = base.path().join("victim");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("keep.txt"), b"x").unwrap();
        fs::write(base.path().join("sibling.txt"), b"x").unwrap();

        for bad in [
            "",
            ".",
            "..",
            "../victim",
            "..\\victim",
            "good/..",
            "good/../../victim",
            "/abs",
            "\\abs",
            "C:\\",
            "C:victim",
            "good\0",
            "a/b",
            "UPPER",
            "-lead",
        ] {
            assert!(uninstall_plugin(&root, bad).is_err(), "{bad:?}");
        }
        let abs = outside.to_string_lossy().into_owned();
        assert!(uninstall_plugin(&root, &abs).is_err());

        assert!(outside.join("keep.txt").is_file());
        assert!(base.path().join("sibling.txt").is_file());
        assert!(root.join("good").is_dir());

        assert!(!uninstall_plugin(&root, "missing").unwrap());
        assert!(uninstall_plugin(&root, "good").unwrap());
        assert!(!root.join("good").exists());
        assert!(root.is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn uninstall_refuses_symlink_leaving_root() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("plugins");
        fs::create_dir_all(&root).unwrap();
        let outside = base.path().join("victim");
        fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        assert!(uninstall_plugin(&root, "link").is_err());
        assert!(outside.is_dir());
    }
}
