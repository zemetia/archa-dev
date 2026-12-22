use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{BgError, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelPrecision {
    #[default]
    Fp32,
    Fp16,
    Uint8,
}

impl ModelPrecision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fp32 => "fp32",
            Self::Fp16 => "fp16",
            Self::Uint8 => "uint8",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelVariant {
    pub precision: ModelPrecision,
    pub filename: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModelSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub license: &'static str,
    pub repo_url: &'static str,
    pub input_size: u32,
    pub mean: [f32; 3],
    pub std: [f32; 3],
    pub output_is_logits: bool,
    pub default_precision: ModelPrecision,
    pub variants: &'static [ModelVariant],
}

impl ModelSpec {
    pub fn variant(&self, precision: ModelPrecision) -> Option<&'static ModelVariant> {
        self.variants.iter().find(|v| v.precision == precision)
    }

    pub fn default_variant(&self) -> &'static ModelVariant {
        self.variant(self.default_precision)
            .unwrap_or(&self.variants[0])
    }
}

pub const DEFAULT_MODEL_ID: &str = "birefnet-lite";

const IMAGENET_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const IMAGENET_STD: [f32; 3] = [0.229, 0.224, 0.225];

static BIREFNET_LITE_VARIANTS: &[ModelVariant] = &[
    ModelVariant {
        precision: ModelPrecision::Fp32,
        filename: "birefnet-lite.onnx",
        url: "https://huggingface.co/onnx-community/BiRefNet_lite-ONNX/resolve/main/onnx/model.onnx",
        bytes: 224_005_088,
        sha256: "5600024376f572a557870a5eb0afb1e5961636bef4e1e22132025467d0f03333",
    },
    ModelVariant {
        precision: ModelPrecision::Fp16,
        filename: "birefnet-lite-fp16.onnx",
        url: "https://huggingface.co/onnx-community/BiRefNet_lite-ONNX/resolve/main/onnx/model_fp16.onnx",
        bytes: 114_538_221,
        sha256: "d39b897ceb16ae654c1731f3dba0cf9b368d9cae74b5a57459b455cc8bfec402",
    },
];

static BIREFNET_FULL_VARIANTS: &[ModelVariant] = &[
    ModelVariant {
        precision: ModelPrecision::Fp32,
        filename: "birefnet-full.onnx",
        url: "https://huggingface.co/onnx-community/BiRefNet-ONNX/resolve/main/onnx/model.onnx",
        bytes: 972_666_916,
        sha256: "58f621f00f5d756097615970a88a791584600dcf7c45b18a0a6267535a1ebd3c",
    },
    ModelVariant {
        precision: ModelPrecision::Fp16,
        filename: "birefnet-full-fp16.onnx",
        url: "https://huggingface.co/onnx-community/BiRefNet-ONNX/resolve/main/onnx/model_fp16.onnx",
        bytes: 489_666_272,
        sha256: "3654c741eb80bd926ada8fed1713b506ccf8d30eb1f6487e87eb9f234f33df09",
    },
];

static MODNET_VARIANTS: &[ModelVariant] = &[
    ModelVariant {
        precision: ModelPrecision::Fp32,
        filename: "modnet.onnx",
        url: "https://huggingface.co/Xenova/modnet/resolve/main/onnx/model.onnx",
        bytes: 25_888_640,
        sha256: "07c308cf0fc7e6e8b2065a12ed7fc07e1de8febb7dc7839d7b7f15dd66584df9",
    },
    ModelVariant {
        precision: ModelPrecision::Fp16,
        filename: "modnet-fp16.onnx",
        url: "https://huggingface.co/Xenova/modnet/resolve/main/onnx/model_fp16.onnx",
        bytes: 12_984_781,
        sha256: "25f165da9bfd30830a575f1f0490f1acd995975cb349bc02f3d79332e1fe5cf6",
    },
    ModelVariant {
        precision: ModelPrecision::Uint8,
        filename: "modnet-uint8.onnx",
        url: "https://huggingface.co/Xenova/modnet/resolve/main/onnx/model_uint8.onnx",
        bytes: 6_627_048,
        sha256: "7bad6522b3cde60246e69e234b7786337ef9c88abc790ee5c1aaa6e535b0c61d",
    },
];

/// Permissive-license model registry (MIT / Apache-2.0 only; no BRIA RMBG).
pub static MODEL_REGISTRY: &[ModelSpec] = &[
    ModelSpec {
        id: "birefnet-lite",
        name: "BiRefNet Lite",
        description: "Default general-purpose cutout model with clean hair edges (same as Electron ArchaDev).",
        license: "MIT",
        repo_url: "https://huggingface.co/onnx-community/BiRefNet_lite-ONNX",
        input_size: 1024,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        output_is_logits: true,
        default_precision: ModelPrecision::Fp32,
        variants: BIREFNET_LITE_VARIANTS,
    },
    ModelSpec {
        id: "birefnet-full",
        name: "BiRefNet Full",
        description: "Higher-capacity BiRefNet for fine details; larger download and slower on CPU.",
        license: "MIT",
        repo_url: "https://huggingface.co/onnx-community/BiRefNet-ONNX",
        input_size: 1024,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        output_is_logits: true,
        default_precision: ModelPrecision::Fp16,
        variants: BIREFNET_FULL_VARIANTS,
    },
    ModelSpec {
        id: "modnet",
        name: "MODNet Portrait",
        description: "Lightweight portrait matting model (512x512). Fast on CPU; best for human subjects.",
        license: "Apache-2.0",
        repo_url: "https://huggingface.co/Xenova/modnet",
        input_size: 512,
        mean: [0.5, 0.5, 0.5],
        std: [0.5, 0.5, 0.5],
        output_is_logits: false,
        default_precision: ModelPrecision::Fp32,
        variants: MODNET_VARIANTS,
    },
];

pub fn find_model(id: &str) -> Option<&'static ModelSpec> {
    MODEL_REGISTRY.iter().find(|m| m.id == id)
}

pub fn resolve_model_variant(
    model_id: Option<&str>,
    precision: Option<ModelPrecision>,
) -> Result<(&'static ModelSpec, &'static ModelVariant)> {
    let id = model_id.unwrap_or(DEFAULT_MODEL_ID);
    let spec = find_model(id).ok_or_else(|| BgError::UnknownModel(id.to_owned()))?;
    let prec = precision.unwrap_or(spec.default_precision);
    let variant = spec
        .variant(prec)
        .ok_or_else(|| BgError::UnsupportedPrecision {
            model: spec.id.to_owned(),
            precision: prec.as_str().to_owned(),
        })?;
    Ok((spec, variant))
}

pub fn model_file_path(models_dir: &Path, variant: &ModelVariant) -> PathBuf {
    models_dir.join(variant.filename)
}

pub fn is_model_present(models_dir: &Path, variant: &ModelVariant) -> bool {
    fs::metadata(model_file_path(models_dir, variant))
        .is_ok_and(|m| m.is_file() && m.len() > 1_000_000)
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0_u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}
