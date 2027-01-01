use serde::{Deserialize, Serialize};

use super::audio::AudioSegment;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum VideoFormat {
    Mp4,
    Gif,
}

impl VideoFormat {
    #[must_use]
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Gif => "gif",
        }
    }
}

/// How the pushed frames are encoded (what the webview's canvas produced).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum FrameKind {
    #[default]
    Jpeg,
    Png,
}

/// Everything FFmpeg needs to start one export. The frames themselves follow one by one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub video_id: String,
    pub format: VideoFormat,
    /// Even pixel size of every frame.
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub total_frames: u32,
    /// Output file, chosen by the person (save dialog) or derived for the MCP tool.
    pub path: String,
    #[serde(default)]
    pub frame_kind: FrameKind,
    /// Sounds to mix into an MP4 (ADR-0012); empty = silent video. Ignored for GIF.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio: Vec<AudioSegment>,
}

/// What `video_export` (the MCP tool) asks the open studio to render. The studio owns the frames, so the request waits
/// in the host until the studio takes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ExportIntent {
    pub video_id: String,
    pub format: VideoFormat,
    pub short_side: u32,
    pub path: String,
}
