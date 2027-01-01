//! The JSON spec of a video project. Scene *code* is not part of it (see `store`): sliders change `params`,
//! the code reads them through `ctx.params`, so the code never has to be rewritten for a tweak.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::animation::Transition;
use crate::timeline::Track;

/// Visual style of the whole video.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum VideoStyle {
    /// Image layers at different depths with parallax; the camera slides.
    #[serde(rename = "2.5d")]
    #[cfg_attr(feature = "ts", ts(rename = "2.5d"))]
    TwoPointFiveD,
    /// Text, procedural shapes, particles and lights.
    #[default]
    #[serde(rename = "3d")]
    #[cfg_attr(feature = "ts", ts(rename = "3d"))]
    ThreeD,
}

/// Frame ratio as two positive integers (9:16 is `{ width: 9, height: 16 }`); any ratio is allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Aspect {
    pub width: u32,
    pub height: u32,
}

/// Camera of one shot: a preset id from `data/camera-presets.json` and its parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct CameraSpec {
    pub preset: String,
    /// Motion speed multiplier (0.1 to 3).
    pub speed: f64,
    /// Travel amount multiplier (0.1 to 3).
    pub distance: f64,
    pub easing: String,
    /// Preset specific numbers (`degrees`, `shake`, `lift`, ...).
    #[serde(default)]
    pub extra: BTreeMap<String, f64>,
}

/// A value a slider or colour picker edits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(untagged)]
pub enum ParamValue {
    Number(f64),
    Color(String),
}

/// One editable parameter of a shot; `key` is what scene code reads as `ctx.params[key]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ParamSpec {
    pub key: String,
    pub label: String,
    pub value: ParamValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub step: Option<f64>,
}

/// An image a shot can use (`ctx.assets[name]`). `file` is an asset-library path such as `images/photo.png` (older projects: a bare name in the video cache). The bytes never live in the project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AssetRef {
    pub name: String,
    pub file: String,
    /// Depth for 2.5D layers (0 = far background, 1 = foreground).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub depth: Option<f64>,
}

/// One shot of the storyboard.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Shot {
    pub id: String,
    pub title: String,
    /// What the shot shows, as the storyboard describes it.
    #[serde(default)]
    pub description: String,
    /// Seconds.
    pub duration: f64,
    pub camera: CameraSpec,
    #[serde(default)]
    pub params: Vec<ParamSpec>,
    #[serde(default)]
    pub assets: Vec<AssetRef>,
}

/// A whole video project (without scene code).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct VideoSpec {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub prompt: String,
    pub aspect: Aspect,
    /// Pixels of the SHORT side of the export (1080 = 1080p); see `aspect::MIN_RESOLUTION..=MAX_RESOLUTION`.
    #[serde(default = "default_resolution")]
    pub resolution: u32,
    pub fps: u32,
    #[serde(default)]
    pub style: VideoStyle,
    /// The scene sources (code, camera, params). The timeline plays them through `scene` clips.
    pub shots: Vec<Shot>,
    /// Spec version: 1 = shots only (older files), 2 = `tracks`, 3 = keyframes, effects, transitions (see `upgrade`). Files are upgraded on load.
    #[serde(default = "legacy_version")]
    pub version: u32,
    /// The timeline, bottom track first.
    #[serde(default)]
    pub tracks: Vec<Track>,
    /// Transitions between adjacent clips (spec version 3, ADR-0011).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<Transition>,
    /// Poster frame (JPEG data URL) taken by the studio for "Place on canvas".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub poster: Option<String>,
}

/// Version of a file that has no `version` field.
fn legacy_version() -> u32 {
    1
}

/// Current spec version.
pub const SPEC_VERSION: u32 = 3;

fn default_resolution() -> u32 {
    crate::aspect::DEFAULT_RESOLUTION
}

impl VideoSpec {
    /// Total length in seconds: the end of the last clip (or the shots back to back while there is no timeline).
    #[must_use]
    pub fn duration(&self) -> f64 {
        if self.tracks.is_empty() {
            return self.shots.iter().map(|s| s.duration).sum();
        }
        self.tracks
            .iter()
            .filter(|t| !t.hidden)
            .flat_map(|t| &t.clips)
            .map(crate::timeline::Clip::end)
            .fold(0.0, f64::max)
    }
}

/// What the studio loads: the spec plus the scene code of every shot (by shot id).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct VideoProject {
    pub spec: VideoSpec,
    pub scenes: BTreeMap<String, String>,
}
