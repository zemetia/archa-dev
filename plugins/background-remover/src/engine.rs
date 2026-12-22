use std::{path::Path, time::Instant};

use image::RgbaImage;
use ort::{
    session::{Session, builder::GraphOptimizationLevel},
    value::Tensor,
};
use serde::{Deserialize, Serialize};

use crate::{
    BgError, Result,
    postprocess::{
        PostprocessParams, apply_mask_refined, check_subject_present, encode_mask_png,
        encode_rgba_png, raw_output_to_mask,
    },
    preprocess::{decode_image_bytes, preprocess_rgba},
    registry::{ModelPrecision, is_model_present, model_file_path, resolve_model_variant},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExecutionProvider {
    #[default]
    Cpu,
    DirectMl,
    Auto,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BgRemoveOptions {
    pub model_id: Option<String>,
    pub precision: Option<ModelPrecision>,
    pub provider: ExecutionProvider,
    pub threshold: f32,
    pub feather: f32,
    pub refine_edges: bool,
    pub decontaminate: bool,
}

impl Default for BgRemoveOptions {
    fn default() -> Self {
        Self {
            model_id: None,
            precision: None,
            provider: ExecutionProvider::Cpu,
            threshold: 0.5,
            feather: 0.0,
            refine_edges: true,
            decontaminate: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BgRemoveOutput {
    pub rgba_png: Vec<u8>,
    pub mask_png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub model_id: String,
    pub precision: ModelPrecision,
    pub provider_used: String,
    pub load_ms: u64,
    pub infer_ms: u64,
    pub refine_ms: u64,
    pub total_ms: u64,
}

/// Initializes ONNX Runtime dynamically from `runtime_lib_path` (no static linking).
pub fn init_runtime_from(runtime_lib_path: &Path) -> Result<()> {
    if !runtime_lib_path.is_file() {
        return Err(BgError::RuntimeMissing(
            runtime_lib_path.display().to_string(),
        ));
    }
    let _ = ort::init_from(runtime_lib_path)
        .map_err(|e| BgError::Inference(e.to_string()))?
        .commit();
    Ok(())
}

#[cfg(target_os = "windows")]
fn build_session_dml(model_path: &Path) -> Result<Session> {
    let session = Session::builder()
        .map_err(|e| BgError::Inference(e.to_string()))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| BgError::Inference(e.to_string()))?
        .with_memory_pattern(false)
        .map_err(|e| BgError::Inference(e.to_string()))?
        .with_execution_providers([ort::ep::DirectML::default().build()])
        .map_err(|e| BgError::Inference(e.to_string()))?
        .commit_from_file(model_path)
        .map_err(|e| BgError::Inference(e.to_string()))?;
    Ok(session)
}

#[cfg(not(target_os = "windows"))]
fn build_session_dml(_model_path: &Path) -> Result<Session> {
    Err(BgError::Inference(
        "DirectML is only supported on Windows".into(),
    ))
}

fn build_session_cpu(model_path: &Path) -> Result<Session> {
    // Memory pattern & CPU arena disabled (ported from Electron ml-host.ts):
    // keeps BiRefNet peak RSS around ~0.5-0.7 GB instead of ~6 GB.
    let session = Session::builder()
        .map_err(|e| BgError::Inference(e.to_string()))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| BgError::Inference(e.to_string()))?
        .with_memory_pattern(false)
        .map_err(|e| BgError::Inference(e.to_string()))?
        .with_execution_providers([ort::ep::CPU::default().with_arena_allocator(false).build()])
        .map_err(|e| BgError::Inference(e.to_string()))?
        .commit_from_file(model_path)
        .map_err(|e| BgError::Inference(e.to_string()))?;
    Ok(session)
}

fn build_session(model_path: &Path, provider: ExecutionProvider) -> Result<(Session, String)> {
    if matches!(
        provider,
        ExecutionProvider::DirectMl | ExecutionProvider::Auto
    ) && let Ok(session) = build_session_dml(model_path)
    {
        return Ok((session, "directml".to_owned()));
    }
    let session = build_session_cpu(model_path)?;
    Ok((session, "cpu".to_owned()))
}

pub fn remove_background_bytes(
    models_dir: &Path,
    runtime_lib_path: &Path,
    image_bytes: &[u8],
    options: &BgRemoveOptions,
) -> Result<BgRemoveOutput> {
    let image = decode_image_bytes(image_bytes)?;
    remove_background_image(models_dir, runtime_lib_path, &image, options)
}

pub fn remove_background_image(
    models_dir: &Path,
    runtime_lib_path: &Path,
    image: &RgbaImage,
    options: &BgRemoveOptions,
) -> Result<BgRemoveOutput> {
    let total_start = Instant::now();
    let (spec, variant) = resolve_model_variant(options.model_id.as_deref(), options.precision)?;
    if !is_model_present(models_dir, variant) {
        return Err(BgError::ModelMissing(
            model_file_path(models_dir, variant).display().to_string(),
        ));
    }
    let model_path = model_file_path(models_dir, variant);

    init_runtime_from(runtime_lib_path)?;

    let preprocessed = preprocess_rgba(image, spec.input_size, spec.mean, spec.std)?;

    let load_start = Instant::now();
    let (mut session, provider_used) = build_session(&model_path, options.provider)?;
    let load_ms = load_start.elapsed().as_millis() as u64;

    let s = spec.input_size as usize;
    let input_tensor = Tensor::from_array(([1usize, 3, s, s], preprocessed.data))
        .map_err(|e| BgError::Inference(e.to_string()))?;

    let infer_start = Instant::now();
    let outputs = session
        .run(ort::inputs![input_tensor])
        .map_err(|e| BgError::Inference(e.to_string()))?;
    let (_shape, raw_output) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|e| BgError::Inference(e.to_string()))?;
    let infer_ms = infer_start.elapsed().as_millis() as u64;

    let plane = s * s;
    if raw_output.len() < plane {
        return Err(BgError::Inference(format!(
            "model returned {} floats, expected at least {plane}",
            raw_output.len()
        )));
    }

    let mask_model = raw_output_to_mask(&raw_output[..plane], spec.output_is_logits);
    check_subject_present(&mask_model)?;

    let refine_start = Instant::now();
    let params = PostprocessParams {
        threshold: options.threshold,
        feather: options.feather,
        refine_edges: options.refine_edges,
        decontaminate: options.decontaminate,
    };
    let (out_image, final_mask) = apply_mask_refined(image, &mask_model, spec.input_size, params)?;
    let rgba_png = encode_rgba_png(&out_image)?;
    let mask_png = encode_mask_png(out_image.width(), out_image.height(), &final_mask)?;
    let refine_ms = refine_start.elapsed().as_millis() as u64;

    Ok(BgRemoveOutput {
        rgba_png,
        mask_png,
        width: out_image.width(),
        height: out_image.height(),
        model_id: spec.id.to_owned(),
        precision: variant.precision,
        provider_used,
        load_ms,
        infer_ms,
        refine_ms,
        total_ms: total_start.elapsed().as_millis() as u64,
    })
}
