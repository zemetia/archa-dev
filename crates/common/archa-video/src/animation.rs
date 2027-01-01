//! Keyframes, clip effects and transitions (ADR-0011, stage C2). Data only: the UI evaluates them as a pure
//! function of time (`engine/animation`), Rust stores, validates and edits them (`animate`, `animation_check`).
//!
//! Property keys a clip can animate: `x`, `y`, `scale`, `rotation`, `opacity` (its layout), `color` (text),
//! `param.<key>` (a parameter of the shot a scene clip plays) and `fx.<effectId>.<param>` (an effect parameter).
//! Keyframe times are seconds from the start of the clip (0..=duration), not source time.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::spec::ParamValue;

/// One value at one time. `easing` shapes the segment from this keyframe to the next one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Keyframe {
    /// Seconds from the start of the clip.
    pub t: f64,
    pub value: ParamValue,
    /// An id from `camera-presets.json` `easings`.
    pub easing: String,
}

/// What an effect does (parameters and ranges: `data/effects.json`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub enum EffectKind {
    FadeIn,
    FadeOut,
    Blur,
    KenBurns,
    ColorGrade,
    TextIn,
    TextOut,
}

/// An effect on one clip. Its numeric parameters can be keyframed as `fx.<id>.<param>`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ClipEffect {
    pub id: String,
    pub kind: EffectKind,
    /// Look of `textIn`/`textOut` (`fade`, `slideUp`, `slideDown`, `pop`, `typewriter`); empty for the others.
    #[serde(default)]
    pub variant: String,
    /// Curve of the effect's own progress (`kenBurns`, `textIn`, `textOut`); empty means `easeInOut`.
    #[serde(default)]
    pub easing: String,
    #[serde(default)]
    pub params: BTreeMap<String, f64>,
}

/// How two adjacent clips of one track meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub enum TransitionKind {
    Crossfade,
    SlideLeft,
    SlideRight,
    WipeLeft,
    WipeRight,
}

/// A transition between two clips that touch on one track (`from` ends where `to` starts). It is centred on the cut:
/// it lasts `duration` seconds, half before and half after; `from` holds its last frame and `to` its first one while
/// they overlap, so the clips themselves never overlap and the total length does not change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Transition {
    pub id: String,
    /// Id of the outgoing clip.
    pub from: String,
    /// Id of the incoming clip.
    pub to: String,
    pub kind: TransitionKind,
    pub duration: f64,
    #[serde(default)]
    pub easing: String,
}
