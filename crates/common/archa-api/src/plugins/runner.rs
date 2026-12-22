use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

use serde::{Deserialize, Serialize};

use super::installer::{is_plugin_installed, load_installed_manifest, plugin_dir};
use super::manifest::PLUGIN_ID_BG_REMOVE;
use crate::{ApiError, Result};

/// Request sent to the `background-remover` plugin sidecar (and exposed via Tauri / MCP).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RemoveBackgroundRequest {
    pub image_path: Option<String>,
    pub image_base64: Option<String>,
    pub model_id: Option<String>,
    pub precision: Option<String>,
    pub provider: Option<String>,
    pub threshold: Option<f32>,
    pub feather: Option<f32>,
    pub refine_edges: Option<bool>,
    pub decontaminate: Option<bool>,
    pub output_path: Option<String>,
    pub mask_output_path: Option<String>,
}

/// Result returned by the `background-remover` plugin sidecar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RemoveBackgroundResult {
    pub width: u32,
    pub height: u32,
    pub model_id: String,
    pub precision: String,
    pub provider_used: String,
    pub output_path: Option<String>,
    pub mask_output_path: Option<String>,
    pub rgba_base64: Option<String>,
    pub mask_base64: Option<String>,
    pub load_ms: u64,
    pub infer_ms: u64,
    pub refine_ms: u64,
    pub total_ms: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SidecarPayload<'a> {
    models_dir: String,
    runtime_lib: String,
    #[serde(flatten)]
    req: &'a RemoveBackgroundRequest,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SidecarReply {
    ok: bool,
    error: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    model_id: Option<String>,
    precision: Option<String>,
    provider_used: Option<String>,
    output_path: Option<String>,
    mask_output_path: Option<String>,
    rgba_base64: Option<String>,
    mask_base64: Option<String>,
    load_ms: Option<u64>,
    infer_ms: Option<u64>,
    refine_ms: Option<u64>,
    total_ms: Option<u64>,
}

/// Executes the installed `background-remover` sidecar binary with `ORT_DYLIB_PATH` pointing to the plugin's
/// dynamically loaded `onnxruntime.dll`. Never auto-installs the plugin.
pub fn run_bg_remove_sidecar(
    plugins_root: &Path,
    req: &RemoveBackgroundRequest,
) -> Result<RemoveBackgroundResult> {
    if !is_plugin_installed(plugins_root, PLUGIN_ID_BG_REMOVE) {
        return Err(ApiError::PluginNotInstalled(PLUGIN_ID_BG_REMOVE.to_owned()));
    }
    let manifest = load_installed_manifest(plugins_root, PLUGIN_ID_BG_REMOVE)
        .ok_or_else(|| ApiError::PluginNotInstalled(PLUGIN_ID_BG_REMOVE.to_owned()))?;

    let dir = plugin_dir(plugins_root, PLUGIN_ID_BG_REMOVE);
    let exe = dir.join(&manifest.entrypoint);
    let runtime_lib = manifest
        .runtime_lib
        .as_deref()
        .map_or_else(|| dir.join("runtime/onnxruntime.dll"), |r| dir.join(r));
    let models_dir = dir.join("models");

    let payload = serde_json::to_vec(&SidecarPayload {
        models_dir: models_dir.display().to_string(),
        runtime_lib: runtime_lib.display().to_string(),
        req,
    })?;

    let mut child = Command::new(&exe)
        .env("ORT_DYLIB_PATH", &runtime_lib)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            ApiError::Unsupported(format!(
                "failed to launch background-remover plugin ({}): {e}",
                exe.display()
            ))
        })?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(&payload)
            .map_err(|e| ApiError::Unsupported(format!("failed to send request to plugin: {e}")))?;
    }

    let output = child
        .wait_with_output()
        .map_err(|e| ApiError::Unsupported(format!("plugin execution failed: {e}")))?;

    let reply: SidecarReply = serde_json::from_slice(&output.stdout).map_err(|e| {
        let stderr = String::from_utf8_lossy(&output.stderr);
        ApiError::Unsupported(format!("invalid plugin response ({e}): {stderr}"))
    })?;

    if !reply.ok {
        return Err(ApiError::Unsupported(
            reply
                .error
                .unwrap_or_else(|| "background-remover plugin failed".to_owned()),
        ));
    }

    Ok(RemoveBackgroundResult {
        width: reply.width.unwrap_or(0),
        height: reply.height.unwrap_or(0),
        model_id: reply.model_id.unwrap_or_default(),
        precision: reply.precision.unwrap_or_default(),
        provider_used: reply.provider_used.unwrap_or_default(),
        output_path: reply.output_path,
        mask_output_path: reply.mask_output_path,
        rgba_base64: reply.rgba_base64,
        mask_base64: reply.mask_base64,
        load_ms: reply.load_ms.unwrap_or(0),
        infer_ms: reply.infer_ms.unwrap_or(0),
        refine_ms: reply.refine_ms.unwrap_or(0),
        total_ms: reply.total_ms.unwrap_or(0),
    })
}
