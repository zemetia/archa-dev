//! FFmpeg frame encoder: the webview renders frame `n` at time `n / fps`, pushes it here, FFmpeg (a sidecar process)
//! writes the MP4 or GIF. Rust owns the file, the job and cancellation.

mod args;
mod audio;
mod ffmpeg;
mod request;
mod session;

pub use args::{FfmpegPlan, build_args};
pub use audio::{
    AudioGraph, AudioSegment, MAX_GAIN_POINTS, MAX_SEGMENTS, audio_graph, audio_issues,
};
pub use ffmpeg::locate_ffmpeg;
pub use request::{ExportIntent, ExportRequest, FrameKind, VideoFormat};
pub use session::{EncodeOutput, Encoder};
