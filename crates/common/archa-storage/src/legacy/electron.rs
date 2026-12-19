use std::path::{Path, PathBuf};

use crate::{Result, StorageError};

/// What the Electron app keeps under `ARCHA_HOME` (default `~/.archadev`), see
/// docs/knowledge/02-feature-inventory.md → "Runtime data".
pub const KNOWN_ENTRIES: &[&str] = &[
    "chats",
    "profiles",
    "skills",
    "skills.json",
    "memory",
    "mcp.json",
    "libraries",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyEntry {
    pub name: &'static str,
    pub path: PathBuf,
    pub exists: bool,
}

/// Looks for known Electron-era data under `archa_home` without reading or changing it.
#[must_use]
pub fn scan(archa_home: &Path) -> Vec<LegacyEntry> {
    KNOWN_ENTRIES
        .iter()
        .map(|name| {
            let path = archa_home.join(name);
            LegacyEntry {
                name,
                exists: path.exists(),
                path,
            }
        })
        .collect()
}

/// Copies settings, chats and libraries into the new store. Not built yet (phase 5).
pub fn import(_archa_home: &Path) -> Result<()> {
    Err(StorageError::NotImplemented("electron legacy import"))
}
