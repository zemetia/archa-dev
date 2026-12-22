//! Official ArchaDev background remover plugin engine.
//! Loaded as a sidecar executable by `archa-api` with `ort` `load-dynamic`.

pub mod engine;
pub mod error;
pub mod postprocess;
pub mod preprocess;
pub mod registry;

pub use engine::{
    BgRemoveOptions, BgRemoveOutput, ExecutionProvider, init_runtime_from, remove_background_bytes,
    remove_background_image,
};
pub use error::{BgError, Result};
pub use postprocess::PostprocessParams;
pub use registry::{
    DEFAULT_MODEL_ID, MODEL_REGISTRY, ModelPrecision, ModelSpec, ModelVariant, find_model,
    is_model_present, model_file_path, resolve_model_variant, sha256_file,
};
