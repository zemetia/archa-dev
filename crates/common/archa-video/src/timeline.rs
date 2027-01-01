//! The multi-track timeline of a video project (ADR-0009, stage C1).
//!
//! A [`Track`] holds [`Clip`]s on one row; tracks are stacked bottom to top (index 0 is the back layer). A `scene`
//! clip plays a shot's three.js code (`shot_id`) and is always the base of the picture; every other kind is a layer
//! composited over it in track order. All times are seconds and the composition is a pure function of time `t`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::animation::{ClipEffect, Keyframe};

/// What a clip shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum ClipKind {
    /// A shot's three.js scene (`shot_id`).
    Scene,
    /// An imported video file (`asset_path`).
    Video,
    /// A picture or SVG (`asset_path`).
    Image,
    /// Text drawn over the picture (`text`).
    Text,
    /// A sound file (`asset_path`), mixed into the preview and the MP4 export (ADR-0012).
    Audio,
}

/// Where and how a layer sits in the frame. Fractions of the frame so it survives any ratio and resolution.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ClipLayout {
    /// Centre, 0..1 of the frame width.
    pub x: f64,
    /// Centre, 0..1 of the frame height.
    pub y: f64,
    /// 1 = the layer fits inside the frame (contain); 2 = twice as large.
    pub scale: f64,
    /// Degrees, clockwise.
    pub rotation: f64,
    /// 0..1.
    pub opacity: f64,
}

impl Default for ClipLayout {
    fn default() -> Self {
        Self {
            x: 0.5,
            y: 0.5,
            scale: 1.0,
            rotation: 0.0,
            opacity: 1.0,
        }
    }
}

/// Look of a text clip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TextStyle {
    pub content: String,
    /// Font size as a fraction of the frame height.
    pub size: f64,
    /// `#rrggbb`.
    pub color: String,
    /// 400 (regular) or 700 (bold).
    pub weight: u32,
}

/// One piece of media on a track.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: String,
    pub kind: ClipKind,
    /// Display name (defaults to the shot title, file name or text).
    #[serde(default)]
    pub name: String,
    /// Seconds from the start of the video.
    pub start: f64,
    /// Seconds on the timeline.
    pub duration: f64,
    /// Where inside the source the clip starts (scene/video/audio), in seconds. The out point is `trim_in + duration`.
    #[serde(default)]
    pub trim_in: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub shot_id: Option<String>,
    /// Length of the source file in seconds (video, audio): the most a trim can reveal. Scene clips use their shot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub source_duration: Option<f64>,
    /// Asset-library path (`images/photo.png`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub asset_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub text: Option<TextStyle>,
    #[serde(default)]
    pub layout: ClipLayout,
    /// Animated properties (ADR-0011): property key to keyframes sorted by time. A property without keyframes uses
    /// its static value (`layout`, `text.color`, the shot's params, the effect's params).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub keyframes: BTreeMap<String, Vec<Keyframe>>,
    /// Effects applied in this order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<ClipEffect>,
    /// Sound level of an `audio` or `video` clip, 0..=2 (1 = as recorded). Can be keyframed as `volume`.
    #[serde(default = "unit_volume", skip_serializing_if = "is_unit_volume")]
    pub volume: f64,
    /// A muted clip keeps its picture but adds no sound to the preview or the export.
    #[serde(default, skip_serializing_if = "is_false")]
    pub muted: bool,
}

/// Highest `volume` a clip can have (2 = +6 dB).
pub const MAX_VOLUME: f64 = 2.0;

fn unit_volume() -> f64 {
    1.0
}

#[allow(clippy::trivially_copy_pass_by_ref)] // the signature serde's `skip_serializing_if` needs
fn is_unit_volume(v: &f64) -> bool {
    (*v - 1.0).abs() < f64::EPSILON
}

#[allow(clippy::trivially_copy_pass_by_ref)] // the signature serde's `skip_serializing_if` needs
fn is_false(v: &bool) -> bool {
    !*v
}

impl Clip {
    /// Seconds from the start of the video where the clip ends.
    #[must_use]
    pub fn end(&self) -> f64 {
        self.start + self.duration
    }
}

/// A row of clips; clips on one track never overlap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub name: String,
    /// A hidden track is skipped by the preview and the export.
    #[serde(default)]
    pub hidden: bool,
    pub clips: Vec<Clip>,
}
