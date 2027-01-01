use serde::{Deserialize, Serialize};

/// Default release asset base URL when no custom server is configured.
pub const DEFAULT_PLUGIN_BASE_URL: &str = "https://github.com/zemetia/archa-dev/releases/download";

/// Official background remover plugin id.
pub const PLUGIN_ID_BG_REMOVE: &str = "background-remover";

/// FFmpeg plugin (Video AI exports): downloaded on first use, never bundled in the installer.
pub const PLUGIN_ID_FFMPEG: &str = "ffmpeg";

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
    /// Lowercase hex SHA-256 digest (64 chars). Required: an empty/malformed value makes install fail closed.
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

/// Resolves the plugin release base URL.
///
/// Production builds always use [`DEFAULT_PLUGIN_BASE_URL`]. Debug builds (dev and tests) may
/// point `ARCHA_PLUGIN_BASE_URL` at a mirror, but only an `https://` URL is honoured. No
/// webview/IPC parameter can influence this.
#[must_use]
pub fn resolve_base_url() -> String {
    #[cfg(debug_assertions)]
    if let Ok(env_url) = std::env::var("ARCHA_PLUGIN_BASE_URL")
        && let Some(url) = sanitize_override_url(&env_url)
    {
        return url;
    }
    DEFAULT_PLUGIN_BASE_URL.to_owned()
}

/// Accepts only a plain `https://host[/path]` URL (no credentials, whitespace or control chars).
#[cfg(any(debug_assertions, test))]
fn sanitize_override_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let rest = trimmed.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let bad = host.is_empty()
        || host.contains('@')
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control());
    (!bad).then(|| trimmed.to_owned())
}

/// True for exactly 64 hex digits (either case).
#[must_use]
pub fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The FFmpeg plugin: one static `ffmpeg.exe` the Video AI export talks to over stdin. The release asset is
/// published separately (like the other plugins); until its digest is filled in, installing fails closed.
fn ffmpeg_manifest(base: &str) -> PluginManifest {
    PluginManifest {
        id: PLUGIN_ID_FFMPEG.to_owned(),
        version: "0.1.0".to_owned(),
        name: "FFmpeg".to_owned(),
        description: "Encodes Video AI exports to MP4 and GIF. Static FFmpeg build (GPL, libx264)."
            .to_owned(),
        license: "GPL-3.0-or-later".to_owned(),
        homepage: "https://github.com/zemetia/archa-dev/tree/feat/tauri-migration/plugins/ffmpeg"
            .to_owned(),
        platform: "windows-x86_64".to_owned(),
        entrypoint: "bin/ffmpeg.exe".to_owned(),
        runtime_lib: None,
        capabilities: PluginCapabilities {
            commands: vec!["video_export_begin".to_owned()],
            mcp_tools: vec!["video_export".to_owned()],
            ui_actions: vec![],
        },
        files: vec![PluginFile {
            path: "bin/ffmpeg.exe".to_owned(),
            url: format!("{base}/plugin-ffmpeg-v0.1.0/ffmpeg-windows-x86_64.exe"),
            bytes: 0,
            sha256: String::new(),
            kind: PluginFileKind::Binary,
            required: true,
            description: "FFmpeg command line encoder (static build)".to_owned(),
        }],
    }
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
    },
        ffmpeg_manifest(base),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_url_must_be_plain_https() {
        assert_eq!(
            sanitize_override_url(" https://mirror.example/rel/ ").as_deref(),
            Some("https://mirror.example/rel")
        );
        for bad in [
            "http://evil.example",
            "ftp://x",
            "file:///c:/x",
            "https://",
            "https://user@evil.example/x",
            "https://a b.example",
            "//evil.example",
            "",
        ] {
            assert_eq!(sanitize_override_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn sha256_hex_format() {
        assert!(is_valid_sha256_hex(&"a".repeat(64)));
        assert!(is_valid_sha256_hex(&"A".repeat(64)));
        assert!(!is_valid_sha256_hex(""));
        assert!(!is_valid_sha256_hex(&"a".repeat(63)));
        assert!(!is_valid_sha256_hex(&"g".repeat(64)));
    }
}
