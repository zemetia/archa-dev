//! FFmpeg frame encoder: the webview renders frame `n` at time `n / fps`, pushes it here, FFmpeg (a sidecar process)
//! writes the MP4 or GIF. Rust owns the file, the job and cancellation.

mod request;

pub use request::{ExportRequest, FrameKind, VideoFormat};
