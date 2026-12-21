//! One struct per node type of the Electron document format (12 types).

use archa_core::Id;
use serde::{Deserialize, Serialize};

use super::base::{NodeBase, Visual};
use crate::style::{Padding, Point, Stroke, ViewBox, yes};
use crate::text::{FontStyle, TextEffect, TextSpan};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct PageNode {
    #[serde(flatten)]
    pub base: NodeBase,
    #[serde(default)]
    pub children: Vec<Id>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    #[default]
    None,
    Row,
    Column,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "kebab-case")]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FrameNode {
    #[serde(flatten)]
    pub base: NodeBase,
    #[serde(flatten)]
    pub visual: Visual,
    #[serde(default)]
    pub children: Vec<Id>,
    #[serde(default)]
    pub corner_radius: f64,
    #[serde(default = "yes")]
    pub clip: bool,
    /// Auto-layout direction.
    #[serde(default)]
    pub layout: Layout,
    #[serde(default)]
    pub gap: f64,
    #[serde(default)]
    pub padding: Padding,
    /// Cross-axis alignment.
    #[serde(default)]
    pub align: Align,
    /// Main-axis distribution.
    #[serde(default)]
    pub justify: Justify,
    /// Grid: at most this many items per line, then a new line. 0 = one line.
    #[serde(default)]
    pub wrap: u32,
    /// Grid: space between lines; null = same as `gap`.
    #[serde(default)]
    pub line_gap: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct GroupNode {
    #[serde(flatten)]
    pub base: NodeBase,
    #[serde(default)]
    pub children: Vec<Id>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct RectNode {
    #[serde(flatten)]
    pub base: NodeBase,
    #[serde(flatten)]
    pub visual: Visual,
    #[serde(default)]
    pub corner_radius: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct EllipseNode {
    #[serde(flatten)]
    pub base: NodeBase,
    #[serde(flatten)]
    pub visual: Visual,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "kebab-case")]
pub enum TextSizing {
    Fixed,
    #[default]
    AutoWidth,
    AutoHeight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum TextCase {
    #[default]
    None,
    Upper,
    Lower,
    Title,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum ListKind {
    #[default]
    None,
    Bullet,
    Number,
}

fn inter() -> String {
    "Inter".to_owned()
}

const fn font_size() -> f64 {
    16.0
}

const fn font_weight() -> u32 {
    400
}

const fn line_height() -> f64 {
    1.3
}

const fn normal() -> FontStyle {
    FontStyle::Normal
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct TextNode {
    #[serde(flatten)]
    pub base: NodeBase,
    #[serde(flatten)]
    pub visual: Visual,
    #[serde(default)]
    pub text: String,
    #[serde(default = "inter")]
    pub font_family: String,
    #[serde(default = "font_size")]
    pub font_size: f64,
    #[serde(default = "font_weight")]
    pub font_weight: u32,
    /// Multiplier of the font size.
    #[serde(default = "line_height")]
    pub line_height: f64,
    #[serde(default)]
    pub letter_spacing: f64,
    #[serde(default)]
    pub text_align: TextAlign,
    #[serde(default)]
    pub text_sizing: TextSizing,
    #[serde(default = "normal")]
    pub font_style: FontStyle,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub strikethrough: bool,
    /// Shown in this case; `text` keeps what was typed.
    #[serde(default)]
    pub text_case: TextCase,
    #[serde(default)]
    pub list: ListKind,
    #[serde(default)]
    pub text_effect: Option<TextEffect>,
    /// Bends the text along an arc: + arches up, - sags down.
    #[serde(default)]
    pub curve: f64,
    #[serde(default)]
    pub spans: Vec<TextSpan>,
}

const fn three() -> u32 {
    3
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct PolygonNode {
    #[serde(flatten)]
    pub base: NodeBase,
    #[serde(flatten)]
    pub visual: Visual,
    /// Regular polygon inscribed in the box; 3 = triangle.
    #[serde(default = "three")]
    pub sides: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum FillRule {
    #[default]
    Nonzero,
    Evenodd,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum LineCap {
    Butt,
    #[default]
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum LineJoin {
    Miter,
    #[default]
    Round,
    Bevel,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PathNode {
    #[serde(flatten)]
    pub base: NodeBase,
    #[serde(flatten)]
    pub visual: Visual,
    /// SVG path data in `view_box` coordinates.
    pub d: String,
    /// Box of `d` that is stretched onto the node size.
    pub view_box: ViewBox,
    #[serde(default)]
    pub fill_rule: FillRule,
    #[serde(default)]
    pub line_cap: LineCap,
    #[serde(default)]
    pub line_join: LineJoin,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum ImageFit {
    Fill,
    Fit,
    #[default]
    Crop,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ImageNode {
    #[serde(flatten)]
    pub base: NodeBase,
    #[serde(flatten)]
    pub visual: Visual,
    /// `asset:images/<file>`, an http(s) URL, or (legacy) a `data:` URL.
    pub src: String,
    #[serde(default)]
    pub fit: ImageFit,
    #[serde(default)]
    pub corner_radius: f64,
}

const fn sticky_size() -> f64 {
    16.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StickyNode {
    #[serde(flatten)]
    pub base: NodeBase,
    #[serde(flatten)]
    pub visual: Visual,
    #[serde(default)]
    pub text: String,
    #[serde(default = "sticky_size")]
    pub font_size: f64,
}

const fn embed_radius() -> f64 {
    12.0
}

/// A live web page on the canvas. The read-only viewer shows a placeholder for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct EmbedNode {
    #[serde(flatten)]
    pub base: NodeBase,
    #[serde(default)]
    pub url: String,
    #[serde(default = "embed_radius")]
    pub corner_radius: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    Auto,
    Top,
    Right,
    Bottom,
    Left,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ConnectorEnd {
    /// Node this end sticks to; null = a free end at x/y.
    #[serde(default)]
    pub node_id: Option<Id>,
    #[serde(default)]
    pub side: Side,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
}

fn default_end() -> ConnectorEnd {
    ConnectorEnd {
        node_id: None,
        side: Side::Auto,
        x: 100.0,
        y: 0.0,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum Routing {
    #[default]
    Elbow,
    Straight,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum Cap {
    #[default]
    None,
    Arrow,
    Dot,
}

const fn arrow() -> Cap {
    Cap::Arrow
}

const fn connector_radius() -> f64 {
    8.0
}

/// A line between two nodes or points. Its box and `points` are derived from the ends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ConnectorNode {
    #[serde(flatten)]
    pub base: NodeBase,
    #[serde(default = "ConnectorEnd::free_start")]
    pub start: ConnectorEnd,
    #[serde(default = "default_end")]
    pub end: ConnectorEnd,
    #[serde(default)]
    pub routing: Routing,
    #[serde(default = "connector_radius")]
    pub corner_radius: f64,
    #[serde(default)]
    pub start_cap: Cap,
    #[serde(default = "arrow")]
    pub end_cap: Cap,
    #[serde(default)]
    pub strokes: Vec<Stroke>,
    /// Computed route in node coordinates (read-only, rebuilt from start/end by the editor).
    #[serde(default)]
    pub points: Vec<Point>,
}

impl ConnectorEnd {
    const fn free_start() -> Self {
        Self {
            node_id: None,
            side: Side::Auto,
            x: 0.0,
            y: 0.0,
        }
    }
}
