//! Atomic storage for `profiles/accounts.json` and per-account profile folders.

use std::path::{Path, PathBuf};

use super::identity::{AGY_CREDENTIAL_FILE, home_dir};
use super::types::{AccountAgent, StoreFile};

/// Returns the root folder where managed account profiles live.
#[must_use]
pub fn profiles_dir(data_dir: Option<&Path>) -> PathBuf {
    if let Some(dir) = data_dir {
        return dir.join("profiles");
    }
    if let Some(home) = std::env::var_os("ARCHA_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home).join("profiles");
    }
    if let Some(dir) = std::env::var_os("ARCHA_DATA_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir).join("profiles");
    }
    home_dir().join(".archadev").join("profiles")
}

/// Path to `accounts.json`.
#[must_use]
pub fn accounts_file(root: &Path) -> PathBuf {
    root.join("accounts.json")
}

/// Path to a single account's profile folder.
#[must_use]
pub fn profile_dir(root: &Path, agent: AccountAgent, account_id: &str) -> PathBuf {
    root.join(agent.slug()).join(account_id)
}

/// Loads `accounts.json`, returning an empty store when missing or unreadable.
#[must_use]
pub fn load_store(root: &Path) -> StoreFile {
    let path = accounts_file(root);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return StoreFile::default();
    };
    serde_json::from_str::<StoreFile>(&text).unwrap_or_default()
}

/// Writes `path` atomically with restricted permissions on Unix.
///
/// # Errors
/// Returns a readable reason when directory creation or writing fails.
pub fn write_private_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("invalid path: {}", path.display()))?;
    ensure_private_dir(parent)?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("failed to write {}: {e}", tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("failed to commit {}: {e}", path.display())
    })
}

/// Ensures a directory exists with owner-only permissions on Unix.
///
/// # Errors
/// Returns a readable reason when directory creation fails.
pub fn ensure_private_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("failed to create {}: {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// Saves `accounts.json` atomically.
///
/// # Errors
/// Returns a readable reason on serialization or write failure.
pub fn save_store(root: &Path, store: &StoreFile) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(store)
        .map_err(|e| format!("failed to serialize accounts: {e}"))?;
    write_private_atomic(&accounts_file(root), &bytes)
}

/// Saves an `agy` credential blob into a profile folder.
///
/// # Errors
/// Returns a readable reason when writing fails.
pub fn save_agy_profile(dir: &Path, blob: &[u8]) -> Result<(), String> {
    write_private_atomic(&dir.join(AGY_CREDENTIAL_FILE), blob)
}

const AGY_TARGET_FILE: &str = "agy-target.json";

/// Non-secret keyring target metadata persisted alongside an `agy` credential blob.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AgyTargetMeta {
    pub target: String,
    pub user: String,
}

/// Saves the keyring target name & user for an `agy` profile (never contains secrets).
///
/// # Errors
/// Returns a readable reason when writing fails.
pub fn save_agy_target_meta(dir: &Path, target: &str, user: &str) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(&AgyTargetMeta {
        target: target.to_owned(),
        user: user.to_owned(),
    })
    .map_err(|e| format!("failed to serialize agy target metadata: {e}"))?;
    write_private_atomic(&dir.join(AGY_TARGET_FILE), &bytes)
}

/// Reads the saved keyring target metadata for an `agy` profile, if present.
#[must_use]
pub fn read_agy_target_meta(dir: &Path) -> Option<AgyTargetMeta> {
    let text = std::fs::read_to_string(dir.join(AGY_TARGET_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}
