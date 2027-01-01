//! Frames of a library video for the export: extracted once by FFmpeg into the cache, then read one by one.

use std::fs;
use std::path::PathBuf;

use archa_assets::AssetKind;
use archa_video::VideoError;
use archa_video::encode::locate_ffmpeg;
use archa_video::frames::{FrameJob, extract_frames, frame_file_name};
use serde::{Deserialize, Serialize};

use crate::{Api, ApiError, Result};

const MAX_FRAMES: u32 = 7_200;
const MAX_SIDE: u32 = 4_096;
const MAX_FRAME_BYTES: u64 = 16 * 1024 * 1024;

/// Length and size of a library video.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct VideoProbe {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    /// The file has an audio stream (a sound file has size 0 x 0).
    pub has_audio: bool,
}

/// A ready set of frames: `key` names the cache folder, `count` is how many exist.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ClipFrames {
    pub key: String,
    pub count: u32,
}

impl Api {
    /// Extracts `count` frames of a library video at `fps`, starting `start` seconds in, each at most `max_side` px.
    /// The same request again reuses the cached frames.
    pub fn video_clip_frames(
        &self,
        asset_path: &str,
        start: f64,
        fps: u32,
        count: u32,
        max_side: u32,
    ) -> Result<ClipFrames> {
        if !(1..=120).contains(&fps)
            || !(1..=MAX_FRAMES).contains(&count)
            || !(16..=MAX_SIDE).contains(&max_side)
            || !start.is_finite()
            || start < 0.0
        {
            return Err(ApiError::Unsupported("bad frame request".to_owned()));
        }
        let entry = self.asset_get(asset_path)?;
        if entry.kind != AssetKind::Video && !asset_path.to_ascii_lowercase().ends_with(".gif") {
            return Err(ApiError::Unsupported(format!(
                "\"{asset_path}\" is not a video"
            )));
        }
        let sha = entry.sha256.get(..16).unwrap_or(&entry.sha256);
        let key = format!("{sha}-{}-{fps}-{max_side}", (start * 1000.0).round());
        let dir = self.frames_dir()?.join(&key);
        let have = count_frames(&dir, count);
        if have >= count {
            return Ok(ClipFrames { key, count });
        }
        let ffmpeg = locate_ffmpeg(&self.plugins_dir()?)?;
        let source = self.asset_abs_path(asset_path)?;
        let _ = fs::remove_dir_all(&dir);
        let written = extract_frames(
            &ffmpeg,
            &FrameJob {
                source: &source,
                out_dir: &dir,
                start,
                fps,
                count,
                max_side,
            },
        )?;
        if written == 0 {
            return Err(VideoError::Ffmpeg("the video has no frames there".to_owned()).into());
        }
        Ok(ClipFrames {
            key,
            count: written,
        })
    }

    /// Duration, size and sound of a library video or sound file (FFmpeg).
    pub fn video_probe(&self, asset_path: &str) -> Result<VideoProbe> {
        let ffmpeg = locate_ffmpeg(&self.plugins_dir()?)?;
        let source = self.asset_abs_path(asset_path)?;
        let probe = archa_video::frames::probe(&ffmpeg, &source)?.ok_or_else(|| {
            ApiError::Unsupported(format!("\"{asset_path}\" is not a readable video or sound"))
        })?;
        Ok(VideoProbe {
            duration: probe.duration,
            width: probe.width,
            height: probe.height,
            has_audio: probe.has_audio,
        })
    }

    /// One extracted frame (JPEG) by the `key` from [`Api::video_clip_frames`].
    pub fn video_clip_frame(&self, key: &str, index: u32) -> Result<Vec<u8>> {
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(ApiError::Unsupported("bad frame key".to_owned()));
        }
        let path = self.frames_dir()?.join(key).join(frame_file_name(index));
        let meta = fs::metadata(&path).map_err(|e| VideoError::io(&path, &e))?;
        if meta.len() > MAX_FRAME_BYTES {
            return Err(ApiError::Unsupported("frame is too large".to_owned()));
        }
        Ok(fs::read(&path).map_err(|e| VideoError::io(&path, &e))?)
    }

    fn frames_dir(&self) -> Result<PathBuf> {
        let base = match &self.data_dir {
            Some(dir) => dir.clone(),
            None => Self::default_data_dir()?,
        };
        Ok(base.join("cache").join("video-frames"))
    }
}

fn count_frames(dir: &std::path::Path, want: u32) -> u32 {
    (0..want)
        .take_while(|i| dir.join(frame_file_name(*i)).is_file())
        .count()
        .try_into()
        .unwrap_or(0)
}
