//! Rich-text pieces of a text node: the Canva-style effect and the per-range spans.

use serde::{Deserialize, Serialize};

use crate::style::Color;
use crate::style::Paint;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum TextEffectKind {
    Drop,
    Glow,
    Echo,
    Outline,
    Background,
    Splice,
    Hollow,
    Neon,
    Glitch,
}

const fn fifty() -> f64 {
    50.0
}

const fn direction() -> f64 {
    45.0
}

const fn transparency() -> f64 {
    60.0
}

/// One text effect at a time. Sliders are 0-100 and scale with the font size; `direction` is degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct TextEffect {
    #[serde(rename = "type")]
    pub kind: TextEffectKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub color: Option<Color>,
    #[serde(default = "fifty")]
    pub offset: f64,
    #[serde(default = "direction")]
    pub direction: f64,
    #[serde(default)]
    pub blur: f64,
    #[serde(default = "transparency")]
    pub transparency: f64,
    #[serde(default = "fifty")]
    pub thickness: f64,
    #[serde(default = "fifty")]
    pub roundness: f64,
    #[serde(default = "fifty")]
    pub spread: f64,
    #[serde(default = "fifty")]
    pub intensity: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum FontStyle {
    Normal,
    Italic,
}

/// A style for the characters `[start, end)` of the text (UTF-16 offsets). Unset fields keep the node's own style.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TextSpan {
    pub start: u32,
    pub end: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub fills: Option<Vec<Paint>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub font_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub font_weight: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub font_style: Option<FontStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub letter_spacing: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub underline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub strikethrough: Option<bool>,
}
