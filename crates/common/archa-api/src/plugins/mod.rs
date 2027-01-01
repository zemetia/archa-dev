//! Minimal official plugin foundation: manifest, resumable installer with SHA-256 verification,
//! local registry, and crash-isolated sidecar runner.

pub mod installer;
pub mod manifest;
pub mod runner;

pub use installer::{
    checked_plugin_dir, install_plugin, is_plugin_installed, list_plugins, load_installed_manifest,
    plugin_dir, sha256_file, uninstall_plugin, validate_plugin_id,
};
pub use manifest::{
    DEFAULT_PLUGIN_BASE_URL, PLUGIN_ID_BG_REMOVE, PLUGIN_ID_FFMPEG, PluginCapabilities,
    PluginDownloadProgress, PluginFile, PluginFileKind, PluginManifest, PluginState, PluginStatus,
    builtin_manifests, is_valid_sha256_hex, resolve_base_url,
};
pub use runner::{RemoveBackgroundRequest, RemoveBackgroundResult, run_bg_remove_sidecar};
