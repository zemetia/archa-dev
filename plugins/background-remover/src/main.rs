use std::{
    fs,
    io::{self, Read},
    path::PathBuf,
};

use archa_bg_remove::{
    BgRemoveOptions, ExecutionProvider, ModelPrecision, remove_background_bytes,
};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SidecarRequest {
    models_dir: String,
    runtime_lib: String,
    image_path: Option<String>,
    image_base64: Option<String>,
    model_id: Option<String>,
    precision: Option<ModelPrecision>,
    provider: Option<ExecutionProvider>,
    threshold: Option<f32>,
    feather: Option<f32>,
    refine_edges: Option<bool>,
    decontaminate: Option<bool>,
    output_path: Option<String>,
    mask_output_path: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SidecarResponse {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    precision: Option<ModelPrecision>,
    #[serde(skip_serializing_if = "Option::is_none")]
    provider_used: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mask_output_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rgba_base64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mask_base64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    load_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    infer_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    refine_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_ms: Option<u64>,
}

impl SidecarResponse {
    fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(msg.into()),
            width: None,
            height: None,
            model_id: None,
            precision: None,
            provider_used: None,
            output_path: None,
            mask_output_path: None,
            rgba_base64: None,
            mask_base64: None,
            load_ms: None,
            infer_ms: None,
            refine_ms: None,
            total_ms: None,
        }
    }
}

fn run(req: SidecarRequest) -> Result<SidecarResponse, String> {
    let image_bytes = if let Some(path) = req
        .image_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        fs::read(path).map_err(|e| format!("failed to read {path}: {e}"))?
    } else if let Some(raw) = req
        .image_base64
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let payload = raw.split_once(";base64,").map_or(raw, |(_, d)| d);
        BASE64
            .decode(payload)
            .map_err(|e| format!("invalid imageBase64: {e}"))?
    } else {
        return Err("missing imagePath or imageBase64".into());
    };

    let options = BgRemoveOptions {
        model_id: req.model_id,
        precision: req.precision,
        provider: req.provider.unwrap_or_default(),
        threshold: req.threshold.unwrap_or(0.5),
        feather: req.feather.unwrap_or(0.0),
        refine_edges: req.refine_edges.unwrap_or(true),
        decontaminate: req.decontaminate.unwrap_or(true),
    };

    let out = remove_background_bytes(
        &PathBuf::from(req.models_dir),
        &PathBuf::from(req.runtime_lib),
        &image_bytes,
        &options,
    )
    .map_err(|e| e.to_string())?;

    let output_path = if let Some(path) = req
        .output_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        fs::write(path, &out.rgba_png).map_err(|e| format!("failed to write {path}: {e}"))?;
        Some(path.to_owned())
    } else {
        None
    };

    let mask_output_path = if let Some(path) = req
        .mask_output_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        fs::write(path, &out.mask_png).map_err(|e| format!("failed to write {path}: {e}"))?;
        Some(path.to_owned())
    } else {
        None
    };

    Ok(SidecarResponse {
        ok: true,
        error: None,
        width: Some(out.width),
        height: Some(out.height),
        model_id: Some(out.model_id),
        precision: Some(out.precision),
        provider_used: Some(out.provider_used),
        rgba_base64: output_path.is_none().then(|| BASE64.encode(&out.rgba_png)),
        mask_base64: mask_output_path
            .is_none()
            .then(|| BASE64.encode(&out.mask_png)),
        output_path,
        mask_output_path,
        load_ms: Some(out.load_ms),
        infer_ms: Some(out.infer_ms),
        refine_ms: Some(out.refine_ms),
        total_ms: Some(out.total_ms),
    })
}

fn main() {
    let mut input = String::new();
    let resp = match io::stdin().read_to_string(&mut input) {
        Ok(_) => match serde_json::from_str::<SidecarRequest>(&input) {
            Ok(req) => run(req).unwrap_or_else(SidecarResponse::err),
            Err(e) => SidecarResponse::err(format!("invalid request JSON: {e}")),
        },
        Err(e) => SidecarResponse::err(format!("failed to read stdin: {e}")),
    };
    let json = serde_json::to_string(&resp)
        .unwrap_or_else(|e| format!(r#"{{"ok":false,"error":"serialize failed: {e}"}}"#));
    println!("{json}");
    if !resp.ok {
        std::process::exit(1);
    }
}
