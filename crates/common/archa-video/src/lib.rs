//! Video AI (beta). See the README for the module map.

pub mod aspect;
pub mod encode;
mod error;
pub mod presets;
pub mod rules;
pub mod spec;
pub mod store;
pub mod validate;

pub use error::{Result, VideoError};
pub use encode::{ExportRequest, FrameKind, VideoFormat};
pub use spec::{
    Aspect, AssetRef, CameraSpec, ParamSpec, ParamValue, Shot, VideoProject, VideoSpec, VideoStyle,
};
pub use store::{VideoStore, VideoSummary};
