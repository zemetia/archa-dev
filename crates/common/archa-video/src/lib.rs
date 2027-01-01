//! Video AI (beta). See the README for the module map.
#![cfg_attr(test, allow(clippy::assert_is_empty))]

pub mod animate;
pub mod animation;
pub mod animation_check;
pub mod aspect;
pub mod edit;
pub mod effects;
pub mod encode;
mod error;
pub mod frames;
pub mod patch;
pub mod presets;
pub mod rules;
pub mod spec;
pub mod store;
pub mod timeline;
pub mod timeline_check;
pub mod upgrade;
pub mod validate;

pub use animation::{ClipEffect, EffectKind, Keyframe, Transition, TransitionKind};
pub use encode::{ExportRequest, FrameKind, VideoFormat};
pub use error::{Result, VideoError};
pub use spec::{
    Aspect, AssetRef, CameraSpec, ParamSpec, ParamValue, SPEC_VERSION, Shot, VideoProject,
    VideoSpec, VideoStyle,
};
pub use store::{VideoStore, VideoSummary};
pub use timeline::{Clip, ClipKind, ClipLayout, MAX_VOLUME, TextStyle, Track};
