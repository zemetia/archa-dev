//! Colours, fills, strokes, effects and the sizing/padding value types. Shapes and defaults mirror the Electron
//! app's zod schema (`packages/schema/src/nodes.ts`, `color.ts`) so old documents load without loss.

use serde::{Deserialize, Serialize};

pub(crate) const fn yes() -> bool {
    true
}

pub(crate) const fn one() -> f64 {
    1.0
}

/// oklch colour (lightness 0-1, chroma 0-0.5, hue in degrees, alpha 0-1).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Color {
    pub l: f64,
    pub c: f64,
    pub h: f64,
    #[serde(default = "one")]
    pub a: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct GradientStop {
    /// 0 = start of the gradient, 1 = end.
    pub position: f64,
    pub color: Color,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

const fn half() -> Point {
    Point { x: 0.5, y: 0.5 }
}

const fn angle_180() -> f64 {
    180.0
}

/// How an image paint fills its box (`tile` repeats at natural size × scale).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum PaintFit {
    Fill,
    Fit,
    #[default]
    Crop,
    Tile,
}

/// A fill layer. Fills stack bottom to top (the last paint is on top).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Paint {
    Solid {
        color: Color,
        #[serde(default = "yes")]
        visible: bool,
    },
    #[serde(rename_all = "camelCase")]
    LinearGradient {
        stops: Vec<GradientStop>,
        /// CSS angle in degrees: 0 = to top, 90 = to right, 180 = to bottom.
        #[serde(default = "angle_180")]
        angle: f64,
        #[serde(default = "yes")]
        visible: bool,
    },
    #[serde(rename_all = "camelCase")]
    RadialGradient {
        stops: Vec<GradientStop>,
        /// Centre as a fraction of the box.
        #[serde(default = "half")]
        center: Point,
        /// Ellipse radii as a fraction of width / height.
        #[serde(default = "half")]
        radius: Point,
        #[serde(default = "yes")]
        visible: bool,
    },
    #[serde(rename_all = "camelCase")]
    Image {
        /// `asset:images/<file>`, an http(s) URL, or (legacy) a `data:` URL.
        src: String,
        #[serde(default)]
        fit: PaintFit,
        #[serde(default = "one")]
        scale: f64,
        #[serde(default = "one")]
        opacity: f64,
        #[serde(default = "yes")]
        visible: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum StrokeAlign {
    #[default]
    Inside,
    Center,
    Outside,
}

const fn stroke_width() -> f64 {
    1.0
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Stroke {
    pub color: Color,
    #[serde(default = "stroke_width")]
    pub width: f64,
    #[serde(default)]
    pub align: StrokeAlign,
    #[serde(default = "yes")]
    pub visible: bool,
}

const fn shadow_y() -> f64 {
    4.0
}

const fn shadow_blur() -> f64 {
    12.0
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Shadow {
    #[serde(default)]
    pub x: f64,
    #[serde(default = "shadow_y")]
    pub y: f64,
    #[serde(default = "shadow_blur")]
    pub blur: f64,
    pub color: Color,
    #[serde(default = "yes")]
    pub visible: bool,
}

const fn blur_radius() -> f64 {
    8.0
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Blur {
    #[serde(default = "blur_radius")]
    pub radius: f64,
    #[serde(default = "yes")]
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Effect {
    DropShadow(Shadow),
    InnerShadow(Shadow),
    /// Blurs the node itself.
    LayerBlur(Blur),
    /// Blurs what is behind the node (frosted glass).
    BackgroundBlur(Blur),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum SizingMode {
    /// Own size.
    #[default]
    Fixed,
    /// Fit children / text.
    Hug,
    /// Take the remaining space of an auto-layout parent.
    Fill,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(default)]
pub struct Sizing {
    pub horizontal: SizingMode,
    pub vertical: SizingMode,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(default)]
pub struct Padding {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

/// A rectangle such as an SVG `viewBox`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct ViewBox {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
