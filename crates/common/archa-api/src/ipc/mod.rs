//! Local IPC endpoint for the desktop app (Windows named pipe with per-user ACL; Unix domain socket with mode 0600)
//! so external MCP clients (`archa-mcp`) proxy live canvas and browser state while the desktop is running.

mod acl;
mod client;
mod server;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub use client::IpcClient;
pub use server::IpcServer;

/// Metadata written atomically to `<data_dir>/runtime/desktop.json` while the desktop IPC endpoint is listening.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveryInfo {
    pub pid: u32,
    pub endpoint: String,
    pub started_at: i64,
    pub version: String,
}

/// Announcement file inside `data_dir` used by `archa-mcp` to locate the running desktop instance.
#[must_use]
pub fn discovery_path(data_dir: &Path) -> PathBuf {
    data_dir.join("runtime").join("desktop.json")
}

/// Deterministic per-user, per-data-dir local IPC endpoint path.
#[must_use]
pub fn endpoint_for_dir(data_dir: &Path) -> String {
    let tag = dir_tag(data_dir);
    #[cfg(windows)]
    {
        let user = sanitize_segment(
            std::env::var("USERNAME").as_deref().unwrap_or("user"),
            "user",
            32,
        );
        format!(r"\\.\pipe\archadev-v2-{user}-{tag}")
    }
    #[cfg(not(windows))]
    {
        data_dir
            .join("runtime")
            .join(format!("desktop-{tag}.sock"))
            .display()
            .to_string()
    }
}

fn dir_tag(data_dir: &Path) -> String {
    let canonical = crate::documents::canonical_path(data_dir);
    let mut hasher = Sha256::new();
    hasher.update(canonical.to_string_lossy().as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(12);
    for byte in &digest[..6] {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

#[cfg(windows)]
fn sanitize_segment(raw: &str, fallback: &str, max: usize) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(max)
        .collect();
    if cleaned.is_empty() {
        fallback.to_owned()
    } else {
        cleaned
    }
}
