use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use crate::{Result, StorageError};

/// Overrides the data directory for desktop, CLI and MCP alike (tests, portable installs, side-by-side profiles).
pub const DATA_DIR_ENV: &str = "ARCHA_DATA_DIR";
/// Folder name under the per-OS application data directory.
pub const DATA_DIR_NAME: &str = "ArchaDev";
/// Sub-folder for this generation of the app. Electron (v1) keeps its `userData` in `ArchaDev` itself, so v2 never mixes
/// with it: the full default is `%APPDATA%\ArchaDev\v2`.
pub const DATA_DIR_GENERATION: &str = "v2";
/// SQLite file inside the data directory.
pub const DB_FILE: &str = "archa.db";

/// Operating-system family, as far as data directory conventions go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
    Other,
}

impl Os {
    #[must_use]
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Other
        }
    }
}

/// The one data directory every front end uses: `$ARCHA_DATA_DIR`, else `%APPDATA%\ArchaDev\v2` (Windows),
/// `~/Library/Application Support/ArchaDev/v2` (macOS) or `$XDG_DATA_HOME/ArchaDev/v2` / `~/.local/share/ArchaDev/v2`.
pub fn default_data_dir() -> Result<PathBuf> {
    data_dir_for(Os::current(), |name| std::env::var_os(name))
}

/// [`default_data_dir`] with the OS and the environment passed in, so every branch is testable.
pub fn data_dir_for(os: Os, var: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf> {
    let get = |name: &str| var(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = get(DATA_DIR_ENV) {
        return Ok(dir);
    }
    let base = match os {
        Os::Windows => get("APPDATA").ok_or(StorageError::NoDataDir("APPDATA"))?,
        Os::MacOs => get("HOME")
            .ok_or(StorageError::NoDataDir("HOME"))?
            .join("Library")
            .join("Application Support"),
        Os::Other => match get("XDG_DATA_HOME") {
            Some(dir) => dir,
            None => get("HOME")
                .ok_or(StorageError::NoDataDir("HOME"))?
                .join(".local")
                .join("share"),
        },
    };
    Ok(base.join(DATA_DIR_NAME).join(DATA_DIR_GENERATION))
}

/// Database file inside `dir`.
#[must_use]
pub fn db_path(dir: &Path) -> PathBuf {
    dir.join(DB_FILE)
}
