use std::path::{Path, PathBuf};

/// Persistent storage for pages the agent browses (cookies, logins).
///
/// Electron kept this in the `persist:archa-browser` partition; WebView2 uses its own user-data folder,
/// so people re-login once after cutover (docs/blueprint/03-migration-phases.md).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserProfile {
    pub name: String,
    pub data_dir: PathBuf,
}

impl BrowserProfile {
    pub const DEFAULT_NAME: &'static str = "archa-browser";

    /// Profile stored under `<app_data>/browser/<name>`.
    #[must_use]
    pub fn in_app_data(app_data: &Path, name: &str) -> Self {
        Self {
            name: name.to_owned(),
            data_dir: app_data.join("browser").join(name),
        }
    }
}
