use serde::{Deserialize, Serialize};

/// Default release asset base URL when no custom server is configured.
pub const DEFAULT_PLUGIN_BASE_URL: &str = "https://github.com/zemetia/archa-dev/releases/download";

/// Official background remover plugin id.
pub const PLUGIN_ID_BG_REMOVE: &str = "background-remover";

/// Kind of file inside a plugin manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum PluginFileKind {
    Binary,
    Runtime,
    Model,
    Asset,
}

/// A single downloadable file in a plugin manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PluginFile {
    /// Relative path inside `<data_dir>/plugins/<id>/`.
    pub path: String,
    pub url: String,
    pub bytes: u64,
    /// Lowercase hex SHA-256 digest (empty string skips verification during local dev).
    pub sha256: String,
    pub kind: PluginFileKind,
    pub required: bool,
    #[serde(default)]
    pub description: String,
}

/// Capabilities contributed by a plugin once installed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PluginCapabilities {
    pub commands: Vec<String>,
    pub mcp_tools: Vec<String>,
    pub ui_actions: Vec<String>,
}

/// Official or third-party plugin manifest (`plugin.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub id: String,
    pub version: String,
    pub name: String,
    pub description: String,
    pub license: String,
    pub homepage: String,
    pub platform: String,
    pub entrypoint: String,
    pub runtime_lib: Option<String>,
    pub capabilities: PluginCapabilities,
    pub files: Vec<PluginFile>,
}

/// Installation state reported to UI & Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "snake_case")]
pub enum PluginState {
    NotInstalled,
    Installed,
    UpdateAvailable,
}

/// Status snapshot of a plugin for UI / Settings display.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PluginStatus {
    pub id: String,
    pub name: String,
    pub description: String,
    pub license: String,
    pub version: String,
    pub installed_version: Option<String>,
    pub state: PluginState,
    pub total_required_bytes: u64,
    pub total_optional_bytes: u64,
    pub capabilities: PluginCapabilities,
    pub files: Vec<PluginFile>,
}

/// Progress event emitted while installing/updating a plugin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PluginDownloadProgress {
    pub plugin_id: String,
    pub file_path: String,
    pub file_index: usize,
    pub file_count: usize,
    pub received: u64,
    pub total: u64,
    pub overall_received: u64,
    pub overall_total: u64,
}

/// Resolves the configured plugin base URL (`override_url` > `ARCHA_PLUGIN_BASE_URL` > GitHub Releases default).
#[must_use]
pub fn resolve_base_url(override_url: Option<&str>) -> String {
    if let Some(u) = override_url.map(str::trim).filter(|s| !s.is_empty()) {
        return u.trim_end_matches('/').to_owned();
    }
    if let Ok(env_url) = std::env::var("ARCHA_PLUGIN_BASE_URL") {
        let trimmed = env_url.trim();
        if !trimmed.is_empty() {
            return trimmed.trim_end_matches('/').to_owned();
        }
    }
    DEFAULT_PLUGIN_BASE_URL.to_owned()
}

/// Built-in catalog of official first-party plugins.
#[must_use]
pub fn builtin_manifests(base_url: &str) -> Vec<PluginManifest> {
    let base = base_url.trim_end_matches('/');
    let rel = format!("{base}/plugin-background-remover-v0.1.0");
    vec![PluginManifest {
        id: PLUGIN_ID_BG_REMOVE.to_owned(),
        version: "0.1.0".to_owned(),
        name: "Hapus Background".to_owned(),
        description: "On-device background removal powered by BiRefNet lite (MIT) and ONNX Runtime loaded dynamically from the plugin folder.".to_owned(),
        license: "MIT".to_owned(),
        homepage: "https://github.com/zemetia/archa-dev/tree/feat/tauri-migration/plugins/background-remover".to_owned(),
        platform: "windows-x86_64".to_owned(),
        entrypoint: "bin/archa-bg-remove.exe".to_owned(),
        runtime_lib: Some("runtime/onnxruntime.dll".to_owned()),
        capabilities: PluginCapabilities {
            commands: vec!["remove_background".to_owned()],
            mcp_tools: vec!["remove_background".to_owned()],
            ui_actions: vec!["image.removeBackground".to_owned()],
        },
        files: vec![
            PluginFile {
                path: "bin/archa-bg-remove.exe".to_owned(),
                url: format!("{rel}/archa-bg-remove-windows-x86_64.exe"),
                bytes: 0,
                sha256: String::new(),
                kind: PluginFileKind::Binary,
                required: true,
                description: "Sidecar inference executable (ort load-dynamic)".to_owned(),
            },
            PluginFile {
                path: "runtime/onnxruntime.dll".to_owned(),
                url: format!("{rel}/onnxruntime.dll"),
                bytes: 13_500_000,
                sha256: String::new(),
                kind: PluginFileKind::Runtime,
                required: true,
                description: "ONNX Runtime shared library (CPU; loaded dynamically)".to_owned(),
            },
            PluginFile {
                path: "runtime/DirectML.dll".to_owned(),
                url: format!("{rel}/DirectML.dll"),
                bytes: 18_527_776,
                sha256: String::new(),
                kind: PluginFileKind::Runtime,
                required: false,
                description: "Optional DirectML GPU provider library for Windows".to_owned(),
            },
            PluginFile {
                path: "models/birefnet-lite.onnx".to_owned(),
                url: "https://huggingface.co/onnx-community/BiRefNet_lite-ONNX/resolve/main/onnx/model.onnx".to_owned(),
                bytes: 224_005_088,
                sha256: "5600024376f572a557870a5eb0afb1e5961636bef4e1e22132025467d0f03333".to_owned(),
                kind: PluginFileKind::Model,
                required: true,
                description: "BiRefNet Lite FP32 (default, MIT, 1024x1024)".to_owned(),
            },
            PluginFile {
                path: "models/birefnet-lite-fp16.onnx".to_owned(),
                url: "https://huggingface.co/onnx-community/BiRefNet_lite-ONNX/resolve/main/onnx/model_fp16.onnx".to_owned(),
                bytes: 114_538_221,
                sha256: "d39b897ceb16ae654c1731f3dba0cf9b368d9cae74b5a57459b455cc8bfec402".to_owned(),
                kind: PluginFileKind::Model,
                required: false,
                description: "BiRefNet Lite FP16 (MIT, 1024x1024, smaller download)".to_owned(),
            },
            PluginFile {
                path: "models/modnet.onnx".to_owned(),
                url: "https://huggingface.co/Xenova/modnet/resolve/main/onnx/model.onnx".to_owned(),
                bytes: 25_888_640,
                sha256: "07c308cf0fc7e6e8b2065a12ed7fc07e1de8febb7dc7839d7b7f15dd66584df9".to_owned(),
                kind: PluginFileKind::Model,
                required: false,
                description: "MODNet Portrait FP32 (Apache-2.0, 512x512, fast on CPU)".to_owned(),
            },
        ],
    }]
}
