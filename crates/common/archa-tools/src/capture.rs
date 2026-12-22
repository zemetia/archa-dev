//! Hardened HTML capture sanitizer & converter to canvas layers (`import_capture`).
//! Ported from Electron v1.20.0:
//! - `packages/formats/src/import/capture.ts` (`captureToNodes`, `matchFontFamily`)
//! - `packages/host/src/domains/capture.ts` (`import_capture` MCP tool)
//!
//! Security guarantees:
//! - Capture URLs go through [`crate::url::normalize_navigation_url`] (`http:`/`https:` only;
//!   blocks `javascript:`, `file:`, `data:`, `tauri.localhost`, and `169.254.0.0/16` metadata IPs).
//! - HTML is sanitized purely in Rust — scripts are NEVER executed on the host.
//!   `<script>`, `<style>`, `<iframe>`, `<object>`, `<embed>`, `<noscript>`, comments,
//!   `on*` event handlers, and dangerous URL schemes (`javascript:`, `vbscript:`, `data:`) are stripped.
//! - Hard limits on input HTML size ([`MAX_CAPTURE_HTML_BYTES`]), node count ([`MAX_CAPTURE_NODES`]),
//!   and nesting depth ([`MAX_CAPTURE_DEPTH`]).

use std::collections::BTreeMap;

use archa_core::Id;
use archa_models::{
    Align, Color, Document, Effect, FillRule, FontStyle, FrameNode, ImageFit, ImageNode, Justify,
    Layout, LineCap, LineJoin, ListKind, Node, NodeBase, Op, Padding, Paint, PaintFit, RectNode,
    Shadow, Stroke, StrokeAlign, TextAlign, TextCase, TextNode, TextSizing, TextSpan, Visual,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::url::normalize_navigation_url;
use crate::{Result, Tool, ToolContext, ToolError, ToolScope};

/// Maximum HTML/JSON payload accepted by capture import (5 MiB).
pub const MAX_CAPTURE_HTML_BYTES: usize = 5 * 1024 * 1024;
/// Maximum canvas nodes produced from a single capture import.
pub const MAX_CAPTURE_NODES: usize = 2_000;
/// Maximum recursion depth when converting a captured DOM/layout tree.
pub const MAX_CAPTURE_DEPTH: usize = 64;
/// Recommended timeout for a live browser capture navigation/read.
pub const MAX_CAPTURE_TIMEOUT_SECS: u64 = 30;

/// Electron v1.20.0 scroll-through script (loads lazy images & `data-src` before measuring).
pub const CAPTURE_SCROLL_JS: &str = include_str!("capture_scroll.js.txt");
/// Electron v1.20.0 in-page DOM/computed-style measurement script.
///
/// NOTE: Because `archa-tauri-browser`'s public `BrowserControl` trait does not yet expose a
/// separate `persist:archa-capture` webview partition, captures currently run in the active
/// browser pane. For automated agent calls, `normalize_navigation_url` enforces `http(s)` only
/// and blocks `tauri.localhost` and `169.254.0.0/16`, while localhost/RFC1918 remains permitted
/// for local dev server preview parity with Electron.
pub const CAPTURE_PAGE_JS: &str = include_str!("capture_page.js.txt");

/// Bundled font families matched automatically against webfont names.
pub const BUNDLED_FONT_FAMILIES: &[&str] = &["Geist", "Inter", "Outfit", "Geist Mono"];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureCounts {
    pub frames: u32,
    pub texts: u32,
    pub images: u32,
    pub vectors: u32,
    pub shots: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaptureImport {
    pub root_id: Id,
    pub nodes: Vec<Node>,
    pub counts: CaptureCounts,
    pub dropped: u32,
}

impl CaptureImport {
    /// Converts the imported subtree into atomic `Op::Insert` operations targeting `parent_id`.
    pub fn into_insert_ops(self, parent_id: &Id) -> Result<(Id, Vec<Op>)> {
        let mut ops = Vec::with_capacity(self.nodes.len());
        for mut node in self.nodes {
            if node.id() == &self.root_id {
                node.base_mut().parent_id = Some(parent_id.clone());
            }
            let target_parent = node
                .base()
                .parent_id
                .clone()
                .unwrap_or_else(|| parent_id.clone());
            let value = serde_json::to_value(&node).map_err(|e| ToolError::BadInput {
                tool: "import_capture",
                reason: format!("failed to serialize captured node: {e}"),
            })?;
            ops.push(Op::Insert {
                node: value,
                parent_id: target_parent,
                index: None,
            });
        }
        Ok((self.root_id, ops))
    }
}

// ---------------------------------------------------------------------------
// Electron-compatible layout tree schema (`packages/formats/src/import/capture.ts`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum CapturePaint {
    Solid {
        color: String,
    },
    LinearGradient {
        #[serde(default)]
        angle: Option<f64>,
        stops: Vec<CaptureStop>,
    },
    RadialGradient {
        stops: Vec<CaptureStop>,
    },
    Image {
        src: String,
        #[serde(default)]
        fit: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaptureStop {
    pub color: String,
    pub position: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum CaptureEffect {
    DropShadow {
        x: f64,
        y: f64,
        blur: f64,
        color: String,
    },
    InnerShadow {
        x: f64,
        y: f64,
        blur: f64,
        color: String,
    },
    BackgroundBlur {
        radius: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaptureStroke {
    pub color: String,
    pub width: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaptureSpan {
    pub start: u32,
    pub end: u32,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default, rename = "fontWeight")]
    pub font_weight: Option<u32>,
    #[serde(default, rename = "fontStyle")]
    pub font_style: Option<String>,
    #[serde(default, rename = "fontFamily")]
    pub font_family: Option<String>,
    #[serde(default, rename = "fontSize")]
    pub font_size: Option<f64>,
    #[serde(default)]
    pub underline: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaptureBox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub fills: Vec<CapturePaint>,
    #[serde(default)]
    pub strokes: Vec<CaptureStroke>,
    #[serde(default)]
    pub sides: BTreeMap<String, CaptureStroke>,
    #[serde(default)]
    pub effects: Vec<CaptureEffect>,
    #[serde(default)]
    pub radius: f64,
    #[serde(default = "default_one")]
    pub opacity: f64,
    #[serde(default)]
    pub clip: bool,
    #[serde(default)]
    pub children: Vec<CaptureNode>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub href: Option<String>,
}

const fn default_one() -> f64 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct CaptureText {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub text: String,
    pub font: String,
    pub size: f64,
    pub weight: u32,
    #[serde(default)]
    pub italic: bool,
    pub lh: f64,
    #[serde(default)]
    pub ls: f64,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default = "default_align")]
    pub align: String,
    #[serde(default)]
    pub case: Option<String>,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub strike: bool,
    #[serde(default = "default_lines")]
    pub lines: u32,
    #[serde(default)]
    pub spans: Vec<CaptureSpan>,
    #[serde(default)]
    pub opacity: Option<f64>,
    #[serde(default)]
    pub href: Option<String>,
    #[serde(default)]
    pub vcenter: bool,
}

fn default_align() -> String {
    "left".to_owned()
}

const fn default_lines() -> u32 {
    1
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaptureImage {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub src: String,
    #[serde(default = "default_fit")]
    pub fit: String,
    #[serde(default)]
    pub radius: f64,
    #[serde(default = "default_one")]
    pub opacity: f64,
    #[serde(default)]
    pub alt: Option<String>,
}

fn default_fit() -> String {
    "crop".to_owned()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaptureShot {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default = "default_one")]
    pub opacity: f64,
    #[serde(default)]
    pub src: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaptureSvg {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub svg: String,
    #[serde(default = "default_one")]
    pub opacity: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "lowercase")]
pub enum CaptureNode {
    Box(CaptureBox),
    Text(CaptureText),
    Img(CaptureImage),
    Svg(CaptureSvg),
    Shot(CaptureShot),
}

impl CaptureNode {
    fn rect(&self) -> (f64, f64, f64, f64) {
        match self {
            Self::Box(n) => (n.x, n.y, n.w, n.h),
            Self::Text(n) => (n.x, n.y, n.w, n.h),
            Self::Img(n) => (n.x, n.y, n.w, n.h),
            Self::Svg(n) => (n.x, n.y, n.w, n.h),
            Self::Shot(n) => (n.x, n.y, n.w, n.h),
        }
    }
}

pub struct CaptureImportOptions<'a> {
    pub name: &'a str,
    pub range: Option<(f64, f64)>,
    pub width: f64,
    pub background: Option<&'a str>,
    pub known_fonts: &'a [&'a str],
    pub image_for: &'a dyn Fn(&str) -> Option<String>,
}

/// A family the page used (`"geistSans"`, `"__Inter_a1b2c3"`, `"Inter Variable"`) mapped to one of `known`.
#[must_use]
pub fn match_font_family(family: &str, known: &[&str]) -> String {
    let norm = |s: &str| -> String {
        let trimmed = s.trim_start_matches('_');
        let without_hash = strip_trailing_hex_hash(trimmed);
        without_hash
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    let want = norm(family);
    let mut candidates = vec![want.clone()];
    for suffix in ["variable", "var", "vf", "sans", "display", "text"] {
        if let Some(stem) = want.strip_suffix(suffix) {
            candidates.push(stem.to_owned());
        }
    }
    for cand in candidates {
        if let Some(hit) = known.iter().find(|k| norm(k) == cand) {
            return (*hit).to_owned();
        }
    }
    strip_trailing_hex_hash(family.trim_start_matches('_')).replace('_', " ")
}

fn strip_trailing_hex_hash(s: &str) -> &str {
    if let Some((stem, tail)) = s.rsplit_once('_')
        && tail.len() >= 4
        && tail.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return stem;
    }
    s
}

/// Converts a measured Electron `CaptureBox` layout tree into canvas [`Node`]s.
pub fn capture_layout_to_nodes(
    layout: &CaptureBox,
    opts: &CaptureImportOptions<'_>,
) -> Result<CaptureImport> {
    let (y0, y1) = opts.range.unwrap_or((0.0, layout.y + layout.h));
    let mut counts = CaptureCounts::default();
    let mut dropped = 0_u32;
    let mut nodes: Vec<Node> = Vec::new();
    let mut child_ids: Vec<Id> = Vec::new();

    let root_id = Id::new();
    let fills = if layout.fills.is_empty() {
        opts.background
            .and_then(parse_css_color)
            .map(|color| {
                vec![Paint::Solid {
                    color,
                    visible: true,
                }]
            })
            .unwrap_or_default()
    } else {
        convert_paints(&layout.fills, opts.image_for)
    };

    let mut ctx = ConvertCtx {
        y0,
        y1,
        known_fonts: opts.known_fonts,
        image_for: opts.image_for,
        counts: &mut counts,
        dropped: &mut dropped,
        nodes: &mut nodes,
    };

    for child in &layout.children {
        convert_box_child(child, &root_id, 0.0, y0, 1.0, 0, &mut ctx, &mut child_ids)?;
    }

    let mut base = NodeBase::new(root_id.clone(), opts.name);
    base.width = opts.width.max(1.0);
    base.height = (y1 - y0).max(1.0);
    let root = Node::Frame(FrameNode {
        base,
        visual: Visual {
            fills,
            ..Visual::default()
        },
        children: child_ids,
        corner_radius: 0.0,
        clip: true,
        layout: Layout::None,
        gap: 0.0,
        padding: Padding::default(),
        align: Align::Start,
        justify: Justify::Start,
        wrap: 0,
        line_gap: None,
    });
    // Root first so `Op::Insert` always inserts parent before children.
    nodes.insert(0, root);

    Ok(CaptureImport {
        root_id,
        nodes,
        counts,
        dropped,
    })
}

struct ConvertCtx<'a> {
    y0: f64,
    y1: f64,
    known_fonts: &'a [&'a str],
    image_for: &'a dyn Fn(&str) -> Option<String>,
    counts: &'a mut CaptureCounts,
    dropped: &'a mut u32,
    nodes: &'a mut Vec<Node>,
}

fn has_paint(b: &CaptureBox) -> bool {
    !b.fills.is_empty() || !b.strokes.is_empty() || !b.effects.is_empty() || !b.sides.is_empty()
}

fn overlaps(y: f64, h: f64, y0: f64, y1: f64) -> bool {
    y < y1 && y + h > y0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn name_of_text(t: &str) -> String {
    let joined = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let clipped: String = joined.chars().take(32).collect();
    if clipped.is_empty() {
        "Text".to_owned()
    } else {
        clipped
    }
}

fn box_name(b: &CaptureBox) -> String {
    if let Some(label) = &b.label
        && !label.is_empty()
    {
        return label.clone();
    }
    if let Some(id) = &b.id
        && !id.is_empty()
    {
        return id.clone();
    }
    match b.tag.as_str() {
        "header" => "Header",
        "nav" => "Nav",
        "footer" => "Footer",
        "section" => "Section",
        "main" => "Main",
        "a" => "Link",
        "button" => "Button",
        "ul" | "ol" => "List",
        "li" => "Item",
        "form" => "Form",
        "input" => "Input",
        "aside" => "Aside",
        "article" => "Article",
        "::before" | "::after" => "Decoration",
        _ => "Box",
    }
    .to_owned()
}

fn overflows(b: &CaptureBox) -> bool {
    b.children.iter().any(|c| {
        let (cx, cy, cw, ch) = c.rect();
        cx < b.x - 1.0 || cy < b.y - 1.0 || cx + cw > b.x + b.w + 1.0 || cy + ch > b.y + b.h + 1.0
    })
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn convert_box_child(
    node: &CaptureNode,
    parent_id: &Id,
    ox: f64,
    oy: f64,
    parent_opacity: f64,
    depth: usize,
    ctx: &mut ConvertCtx<'_>,
    out_ids: &mut Vec<Id>,
) -> Result<()> {
    if depth > MAX_CAPTURE_DEPTH {
        *ctx.dropped += 1;
        return Ok(());
    }
    if ctx.nodes.len() >= MAX_CAPTURE_NODES {
        *ctx.dropped += 1;
        return Ok(());
    }
    let (_, cy, _, ch) = node.rect();
    if !overlaps(cy, ch, ctx.y0, ctx.y1) {
        return Ok(());
    }

    match node {
        CaptureNode::Box(b) if !has_paint(b) && (!b.clip || !overflows(b)) => {
            let next_op = (parent_opacity * b.opacity).clamp(0.0, 1.0);
            for grandchild in &b.children {
                convert_box_child(
                    grandchild,
                    parent_id,
                    ox,
                    oy,
                    next_op,
                    depth + 1,
                    ctx,
                    out_ids,
                )?;
            }
            Ok(())
        }
        CaptureNode::Box(b) => {
            let id = Id::new();
            ctx.counts.frames += 1;
            let mut base = NodeBase::new(id.clone(), box_name(b));
            base.parent_id = Some(parent_id.clone());
            base.x = round2(b.x - ox);
            base.y = round2(b.y - oy);
            base.width = b.w.max(1.0);
            base.height = b.h.max(1.0);
            base.opacity = round2((b.opacity * parent_opacity).clamp(0.0, 1.0));
            if let Some(href) = b.href.as_deref().and_then(sanitize_href) {
                base.meta.insert("href".to_owned(), Value::String(href));
            }
            let frame_idx = ctx.nodes.len();
            let mut frame_children: Vec<Id> = Vec::new();
            let visual = Visual {
                fills: convert_paints(&b.fills, ctx.image_for),
                strokes: b
                    .strokes
                    .iter()
                    .filter_map(|s| {
                        parse_css_color(&s.color).map(|color| Stroke {
                            color,
                            width: s.width,
                            align: StrokeAlign::Inside,
                            visible: true,
                        })
                    })
                    .collect(),
                effects: b.effects.iter().filter_map(convert_effect).collect(),
            };
            ctx.nodes.push(Node::Frame(FrameNode {
                base,
                visual,
                children: Vec::new(),
                corner_radius: round2(b.radius),
                clip: b.clip,
                layout: Layout::None,
                gap: 0.0,
                padding: Padding::default(),
                align: Align::Start,
                justify: Justify::Start,
                wrap: 0,
                line_gap: None,
            }));

            for child in &b.children {
                convert_box_child(
                    child,
                    &id,
                    b.x,
                    b.y,
                    1.0,
                    depth + 1,
                    ctx,
                    &mut frame_children,
                )?;
            }
            for (side, s) in &b.sides {
                if let Some(color) = parse_css_color(&s.color) {
                    let (rx, ry, rw, rh) = match side.as_str() {
                        "top" => (0.0, 0.0, b.w.max(1.0), s.width),
                        "bottom" => (
                            0.0,
                            (b.h.max(1.0) - s.width).max(0.0),
                            b.w.max(1.0),
                            s.width,
                        ),
                        "left" => (0.0, 0.0, s.width, b.h.max(1.0)),
                        _ => (
                            (b.w.max(1.0) - s.width).max(0.0),
                            0.0,
                            s.width,
                            b.h.max(1.0),
                        ),
                    };
                    let rid = Id::new();
                    let mut rbase = NodeBase::new(rid.clone(), format!("Border {side}"));
                    rbase.parent_id = Some(id.clone());
                    rbase.x = round2(rx);
                    rbase.y = round2(ry);
                    rbase.width = round2(rw.max(1.0));
                    rbase.height = round2(rh.max(1.0));
                    ctx.nodes.push(Node::Rect(RectNode {
                        base: rbase,
                        visual: Visual {
                            fills: vec![Paint::Solid {
                                color,
                                visible: true,
                            }],
                            ..Visual::default()
                        },
                        corner_radius: 0.0,
                    }));
                    frame_children.push(rid);
                }
            }
            if let Some(Node::Frame(f)) = ctx.nodes.get_mut(frame_idx) {
                f.children = frame_children;
            }
            out_ids.push(id);
            Ok(())
        }
        CaptureNode::Text(t) => {
            if t.text.trim().is_empty() {
                *ctx.dropped += 1;
                return Ok(());
            }
            ctx.counts.texts += 1;
            let single = t.lines <= 1 && !t.text.contains('\n');
            let align = match t.align.as_str() {
                "center" => TextAlign::Center,
                "right" => TextAlign::Right,
                _ => TextAlign::Left,
            };
            let auto_width = single && align == TextAlign::Left;
            let slack = if auto_width {
                0.0
            } else {
                (t.w * 0.06).round().max(8.0)
            };
            let shift = match align {
                TextAlign::Center => slack / 2.0,
                TextAlign::Right => slack,
                TextAlign::Left => 0.0,
            };
            let id = Id::new();
            let mut base = NodeBase::new(id.clone(), name_of_text(&t.text));
            base.parent_id = Some(parent_id.clone());
            base.x = round2(t.x - ox - shift);
            base.y = round2(t.y - oy);
            base.width = round2(t.w.max(1.0) + slack);
            base.height = round2(t.h.max(1.0));
            base.opacity = round2((t.opacity.unwrap_or(1.0) * parent_opacity).clamp(0.0, 1.0));
            if let Some(href) = t.href.as_deref().and_then(sanitize_href) {
                base.meta.insert("href".to_owned(), Value::String(href));
            }
            let fills = t
                .color
                .as_deref()
                .and_then(parse_css_color)
                .map(|color| {
                    vec![Paint::Solid {
                        color,
                        visible: true,
                    }]
                })
                .unwrap_or_default();
            let spans = t
                .spans
                .iter()
                .map(|s| TextSpan {
                    start: s.start,
                    end: s.end,
                    fills: s.color.as_deref().and_then(parse_css_color).map(|color| {
                        vec![Paint::Solid {
                            color,
                            visible: true,
                        }]
                    }),
                    font_family: s
                        .font_family
                        .as_deref()
                        .map(|f| match_font_family(f, ctx.known_fonts)),
                    font_size: s.font_size.map(round2),
                    font_weight: s.font_weight.map(clamp_weight),
                    font_style: s.font_style.as_deref().map(|st| {
                        if st == "italic" {
                            FontStyle::Italic
                        } else {
                            FontStyle::Normal
                        }
                    }),
                    letter_spacing: None,
                    underline: s.underline,
                    strikethrough: None,
                })
                .collect();
            let text_node = Node::Text(TextNode {
                base,
                visual: Visual {
                    fills,
                    ..Visual::default()
                },
                text: t.text.clone(),
                font_family: match_font_family(&t.font, ctx.known_fonts),
                font_size: round2(t.size.max(1.0)),
                font_weight: clamp_weight(t.weight),
                line_height: if t.vcenter {
                    round2(t.h.max(1.0) / t.size.max(1.0))
                } else {
                    t.lh.max(0.5)
                },
                letter_spacing: round2(t.ls),
                text_align: align,
                text_sizing: if auto_width {
                    TextSizing::AutoWidth
                } else {
                    TextSizing::AutoHeight
                },
                font_style: if t.italic {
                    FontStyle::Italic
                } else {
                    FontStyle::Normal
                },
                underline: t.underline,
                strikethrough: t.strike,
                text_case: match t.case.as_deref() {
                    Some("upper") => TextCase::Upper,
                    Some("lower") => TextCase::Lower,
                    Some("title") => TextCase::Title,
                    _ => TextCase::None,
                },
                list: ListKind::None,
                text_effect: None,
                curve: 0.0,
                spans,
            });
            ctx.nodes.push(text_node);
            out_ids.push(id);
            Ok(())
        }
        CaptureNode::Img(im) => {
            let Some(src) = (ctx.image_for)(&im.src) else {
                *ctx.dropped += 1;
                return Ok(());
            };
            ctx.counts.images += 1;
            let id = Id::new();
            let mut base = NodeBase::new(
                id.clone(),
                im.alt
                    .as_deref()
                    .map_or_else(|| "Image".to_owned(), name_of_text),
            );
            base.parent_id = Some(parent_id.clone());
            base.x = round2(im.x - ox);
            base.y = round2(im.y - oy);
            base.width = round2(im.w.max(1.0));
            base.height = round2(im.h.max(1.0));
            base.opacity = round2((im.opacity * parent_opacity).clamp(0.0, 1.0));
            ctx.nodes.push(Node::Image(ImageNode {
                base,
                visual: Visual::default(),
                src,
                fit: match im.fit.as_str() {
                    "fill" => ImageFit::Fill,
                    "fit" => ImageFit::Fit,
                    _ => ImageFit::Crop,
                },
                corner_radius: round2(im.radius),
            }));
            out_ids.push(id);
            Ok(())
        }
        CaptureNode::Shot(sh) => {
            let Some(src) = sh.src.as_deref().and_then(ctx.image_for) else {
                *ctx.dropped += 1;
                return Ok(());
            };
            ctx.counts.shots += 1;
            let id = Id::new();
            let mut base = NodeBase::new(id.clone(), "Embedded content");
            base.parent_id = Some(parent_id.clone());
            base.x = round2(sh.x - ox);
            base.y = round2(sh.y - oy);
            base.width = round2(sh.w.max(1.0));
            base.height = round2(sh.h.max(1.0));
            base.opacity = round2((sh.opacity * parent_opacity).clamp(0.0, 1.0));
            ctx.nodes.push(Node::Image(ImageNode {
                base,
                visual: Visual::default(),
                src,
                fit: ImageFit::Fill,
                corner_radius: 0.0,
            }));
            out_ids.push(id);
            Ok(())
        }
        CaptureNode::Svg(sv) => {
            if let Some((d, view_box, fill_hex)) = extract_svg_geometry(&sv.svg, sv.w, sv.h) {
                ctx.counts.vectors += 1;
                let id = Id::new();
                let mut base = NodeBase::new(id.clone(), "Vector");
                base.parent_id = Some(parent_id.clone());
                base.x = round2(sv.x - ox);
                base.y = round2(sv.y - oy);
                base.width = round2(sv.w.max(1.0));
                base.height = round2(sv.h.max(1.0));
                base.opacity = round2((sv.opacity * parent_opacity).clamp(0.0, 1.0));
                // Do NOT persist raw SVG markup in `meta.svg` (reduces attack surface until a real
                // XML-parser-based SVG consumer exists). Only structured path/viewBox/fill data is kept.
                let fills = fill_hex
                    .as_deref()
                    .and_then(parse_css_color)
                    .map(|color| {
                        vec![Paint::Solid {
                            color,
                            visible: true,
                        }]
                    })
                    .unwrap_or_default();
                ctx.nodes.push(Node::Path(archa_models::PathNode {
                    base,
                    visual: Visual {
                        fills,
                        ..Visual::default()
                    },
                    d,
                    view_box,
                    fill_rule: FillRule::Nonzero,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                }));
                out_ids.push(id);
            } else {
                *ctx.dropped += 1;
            }
            Ok(())
        }
    }
}

fn clamp_weight(w: u32) -> u32 {
    ((w + 50) / 100 * 100).clamp(100, 900)
}

fn convert_paints(
    fills: &[CapturePaint],
    image_for: &dyn Fn(&str) -> Option<String>,
) -> Vec<Paint> {
    fills
        .iter()
        .filter_map(|p| match p {
            CapturePaint::Solid { color } => parse_css_color(color).map(|c| Paint::Solid {
                color: c,
                visible: true,
            }),
            CapturePaint::LinearGradient { angle, stops } => {
                let converted: Vec<_> = stops
                    .iter()
                    .filter_map(|s| {
                        parse_css_color(&s.color).map(|color| archa_models::GradientStop {
                            position: s.position,
                            color,
                        })
                    })
                    .collect();
                if converted.is_empty() {
                    None
                } else {
                    Some(Paint::LinearGradient {
                        stops: converted,
                        angle: angle.unwrap_or(180.0),
                        visible: true,
                    })
                }
            }
            CapturePaint::RadialGradient { stops } => {
                let converted: Vec<_> = stops
                    .iter()
                    .filter_map(|s| {
                        parse_css_color(&s.color).map(|color| archa_models::GradientStop {
                            position: s.position,
                            color,
                        })
                    })
                    .collect();
                if converted.is_empty() {
                    None
                } else {
                    Some(Paint::RadialGradient {
                        stops: converted,
                        center: archa_models::Point { x: 0.5, y: 0.5 },
                        radius: archa_models::Point { x: 0.5, y: 0.5 },
                        visible: true,
                    })
                }
            }
            CapturePaint::Image { src, fit } => image_for(src).map(|resolved| Paint::Image {
                src: resolved,
                fit: match fit.as_deref() {
                    Some("fill") => PaintFit::Fill,
                    Some("fit") => PaintFit::Fit,
                    _ => PaintFit::Crop,
                },
                scale: 1.0,
                opacity: 1.0,
                visible: true,
            }),
        })
        .collect()
}

fn convert_effect(e: &CaptureEffect) -> Option<Effect> {
    match e {
        CaptureEffect::DropShadow { x, y, blur, color } => parse_css_color(color).map(|c| {
            Effect::DropShadow(Shadow {
                x: *x,
                y: *y,
                blur: *blur,
                color: c,
                visible: true,
            })
        }),
        CaptureEffect::InnerShadow { x, y, blur, color } => parse_css_color(color).map(|c| {
            Effect::InnerShadow(Shadow {
                x: *x,
                y: *y,
                blur: *blur,
                color: c,
                visible: true,
            })
        }),
        CaptureEffect::BackgroundBlur { radius } => {
            Some(Effect::BackgroundBlur(archa_models::Blur {
                radius: *radius,
                visible: true,
            }))
        }
    }
}

// ---------------------------------------------------------------------------
// HTML sanitizer + lightweight safe DOM-to-canvas converter (no script execution)
// ---------------------------------------------------------------------------

/// Strips dangerous tags (`<script>`, `<style>`, `<iframe>`, `<object>`, `<embed>`, `<noscript>`),
/// HTML comments, inline `on*` event attributes, and dangerous URL schemes (`javascript:`,
/// `vbscript:`, `data:text/html`) from captured HTML.
#[must_use]
pub fn sanitize_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    let bytes = html.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<' {
            // Strip HTML comments `<!-- ... -->`.
            if html[i..].starts_with("<!--") {
                if let Some(end) = html[i + 4..].find("-->") {
                    i += 4 + end + 3;
                    continue;
                }
                break;
            }
            if let Some(gt) = find_tag_end(html, i) {
                let tag_raw = &html[i + 1..gt];
                let tag_name = extract_tag_name(tag_raw);
                if is_dropped_tag(&tag_name) {
                    if !tag_raw.trim_end().ends_with('/') {
                        let close_pat = format!("</{tag_name}");
                        if let Some(close_pos) = find_ascii_ci(&html[gt + 1..], &close_pat) {
                            let after = gt + 1 + close_pos;
                            if let Some(close_gt) = html[after..].find('>') {
                                i = after + close_gt + 1;
                                continue;
                            }
                            break;
                        }
                    }
                    i = gt + 1;
                    continue;
                }
                let cleaned = sanitize_tag(tag_raw);
                out.push('<');
                out.push_str(&cleaned);
                out.push('>');
                i = gt + 1;
                continue;
            }
        }
        if let Some(ch) = html[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn is_dropped_tag(tag: &str) -> bool {
    matches!(
        tag,
        "script" | "style" | "iframe" | "object" | "embed" | "noscript" | "applet" | "base"
    )
}

fn find_tag_end(s: &str, start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    let bytes = s.as_bytes();
    for (idx, &b) in bytes.iter().enumerate().skip(start + 1) {
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'>' {
            return Some(idx);
        }
    }
    None
}

fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    let n = needle.as_bytes();
    if n.is_empty() {
        return Some(0);
    }
    let h = haystack.as_bytes();
    if n.len() > h.len() {
        return None;
    }
    h.windows(n.len()).position(|w| w.eq_ignore_ascii_case(n))
}

fn extract_tag_name(raw: &str) -> String {
    raw.trim()
        .trim_start_matches('/')
        .split(|c: char| c.is_whitespace() || c == '/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn sanitize_tag(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('/') {
        return trimmed.to_owned();
    }
    let self_closing = trimmed.ends_with('/');
    let body = trimmed.trim_end_matches('/').trim_end();
    let split = body.find(char::is_whitespace).unwrap_or(body.len());
    let name = &body[..split];
    let attrs_raw = &body[split..];
    let mut kept = vec![name.to_owned()];

    for (k, v) in parse_attrs(attrs_raw) {
        let lower_k = k.to_ascii_lowercase();
        if lower_k.starts_with("on") || lower_k == "srcdoc" {
            continue;
        }
        if matches!(lower_k.as_str(), "href" | "src" | "action" | "formaction") {
            let safe = if lower_k == "src" {
                sanitize_image_src(&v)
            } else {
                sanitize_href(&v)
            };
            if let Some(clean_url) = safe {
                kept.push(format!("{lower_k}=\"{}\"", escape_attr(&clean_url)));
            }
            continue;
        }
        if matches!(lower_k.as_str(), "alt" | "title" | "id" | "class") {
            kept.push(format!("{lower_k}=\"{}\"", escape_attr(&v)));
        }
    }
    if self_closing {
        format!("{} /", kept.join(" "))
    } else {
        kept.join(" ")
    }
}

fn parse_attrs(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let k_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let key = s[k_start..i].to_owned();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let val = if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                let v = s[v_start..i].to_owned();
                if i < bytes.len() {
                    i += 1;
                }
                v
            } else {
                let v_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                s[v_start..i].to_owned()
            }
        } else {
            String::new()
        };
        if !key.is_empty() {
            out.push((key, val));
        }
    }
    out
}

fn escape_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Sanitizes an `<a href="...">` URL; rejects `javascript:`, `vbscript:`, `data:`, and control chars.
#[must_use]
pub fn sanitize_href(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    if trimmed.starts_with('#') || (trimmed.starts_with('/') && !trimmed.starts_with("//")) {
        return Some(trimmed.to_owned());
    }
    if trimmed.starts_with("./") || trimmed.starts_with("../") {
        return Some(trimmed.to_owned());
    }
    if let Some((scheme, _)) = trimmed.split_once(':') {
        let valid_scheme = !scheme.is_empty()
            && scheme.as_bytes()[0].is_ascii_alphabetic()
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'));
        if valid_scheme {
            let lower = scheme.to_ascii_lowercase();
            return match lower.as_str() {
                "http" | "https" | "mailto" | "tel" => Some(trimmed.to_owned()),
                _ => None,
            };
        }
    }
    Some(trimmed.to_owned())
}

fn sanitize_image_src(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("data:image/png;")
        || lower.starts_with("data:image/jpeg;")
        || lower.starts_with("data:image/webp;")
        || lower.starts_with("data:image/gif;")
    {
        return Some(trimmed.to_owned());
    }
    if trimmed.starts_with('/') && !trimmed.starts_with("//") {
        return Some(trimmed.to_owned());
    }
    None
}

/// Converts raw captured HTML (from `BrowserControl::read_source`) into a safe canvas frame tree.
#[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
pub fn capture_html_to_nodes(
    raw_html: &str,
    title: &str,
    width: f64,
    base_url: Option<&str>,
) -> Result<CaptureImport> {
    if raw_html.len() > MAX_CAPTURE_HTML_BYTES {
        return Err(ToolError::BadInput {
            tool: "import_capture",
            reason: format!(
                "captured HTML exceeds limit ({} bytes > {MAX_CAPTURE_HTML_BYTES} bytes)",
                raw_html.len()
            ),
        });
    }
    let safe_html = sanitize_html(raw_html);
    let page_title = extract_title(&safe_html).unwrap_or_else(|| title.to_owned());
    let mut nodes: Vec<Node> = Vec::new();
    let mut child_ids: Vec<Id> = Vec::new();
    let mut counts = CaptureCounts {
        frames: 1,
        ..CaptureCounts::default()
    };
    let dropped = 0_u32;

    let root_id = Id::new();
    let pad_x = 64.0;
    let content_w = (width - pad_x * 2.0).max(200.0);
    let mut cursor_y = 48.0;

    for block in extract_blocks(&safe_html) {
        if nodes.len() >= MAX_CAPTURE_NODES {
            break;
        }
        match block {
            HtmlBlock::Heading { level, text, href } => {
                let (font_size, weight, lh) = match level {
                    1 => (40.0, 700, 1.15),
                    2 => (28.0, 600, 1.25),
                    3 => (22.0, 600, 1.3),
                    _ => (18.0, 600, 1.35),
                };
                let est_lines = ((text.len() as f64 * font_size * 0.55) / content_w)
                    .ceil()
                    .max(1.0);
                let h = round2(est_lines * font_size * lh);
                let id = Id::new();
                let mut base = NodeBase::new(id.clone(), name_of_text(&text));
                base.parent_id = Some(root_id.clone());
                base.x = pad_x;
                base.y = cursor_y;
                base.width = content_w;
                base.height = h;
                if let Some(u) = href.and_then(|u| resolve_relative(&u, base_url)) {
                    base.meta.insert("href".to_owned(), Value::String(u));
                }
                nodes.push(Node::Text(TextNode {
                    base,
                    visual: Visual {
                        fills: vec![Paint::Solid {
                            color: Color {
                                l: 0.14,
                                c: 0.0,
                                h: 0.0,
                                a: 1.0,
                            },
                            visible: true,
                        }],
                        ..Visual::default()
                    },
                    text,
                    font_family: "Inter".to_owned(),
                    font_size,
                    font_weight: weight,
                    line_height: lh,
                    letter_spacing: -0.02 * font_size,
                    text_align: TextAlign::Left,
                    text_sizing: TextSizing::AutoHeight,
                    font_style: FontStyle::Normal,
                    underline: false,
                    strikethrough: false,
                    text_case: TextCase::None,
                    list: ListKind::None,
                    text_effect: None,
                    curve: 0.0,
                    spans: Vec::new(),
                }));
                child_ids.push(id);
                counts.texts += 1;
                cursor_y += h + 16.0;
            }
            HtmlBlock::Paragraph { text, href } => {
                let font_size = 16.0;
                let lh = 1.5;
                let est_lines = ((text.len() as f64 * font_size * 0.52) / content_w)
                    .ceil()
                    .max(1.0);
                let h = round2(est_lines * font_size * lh);
                let id = Id::new();
                let mut base = NodeBase::new(id.clone(), name_of_text(&text));
                base.parent_id = Some(root_id.clone());
                base.x = pad_x;
                base.y = cursor_y;
                base.width = content_w;
                base.height = h;
                let is_link = href.is_some();
                if let Some(u) = href.and_then(|u| resolve_relative(&u, base_url)) {
                    base.meta.insert("href".to_owned(), Value::String(u));
                }
                nodes.push(Node::Text(TextNode {
                    base,
                    visual: Visual {
                        fills: vec![Paint::Solid {
                            color: if is_link {
                                Color {
                                    l: 0.52,
                                    c: 0.19,
                                    h: 255.0,
                                    a: 1.0,
                                }
                            } else {
                                Color {
                                    l: 0.30,
                                    c: 0.0,
                                    h: 0.0,
                                    a: 1.0,
                                }
                            },
                            visible: true,
                        }],
                        ..Visual::default()
                    },
                    text,
                    font_family: "Inter".to_owned(),
                    font_size,
                    font_weight: 400,
                    line_height: lh,
                    letter_spacing: 0.0,
                    text_align: TextAlign::Left,
                    text_sizing: TextSizing::AutoHeight,
                    font_style: FontStyle::Normal,
                    underline: is_link,
                    strikethrough: false,
                    text_case: TextCase::None,
                    list: ListKind::None,
                    text_effect: None,
                    curve: 0.0,
                    spans: Vec::new(),
                }));
                child_ids.push(id);
                counts.texts += 1;
                cursor_y += h + 12.0;
            }
            HtmlBlock::Image { src, alt } => {
                let Some(resolved) = resolve_relative(&src, base_url) else {
                    continue;
                };
                let h = 320.0;
                let id = Id::new();
                let mut base = NodeBase::new(id.clone(), name_of_text(&alt));
                base.parent_id = Some(root_id.clone());
                base.x = pad_x;
                base.y = cursor_y;
                base.width = content_w;
                base.height = h;
                nodes.push(Node::Image(ImageNode {
                    base,
                    visual: Visual::default(),
                    src: resolved,
                    fit: ImageFit::Crop,
                    corner_radius: 8.0,
                }));
                child_ids.push(id);
                counts.images += 1;
                cursor_y += h + 20.0;
            }
        }
    }

    let mut root_base = NodeBase::new(root_id.clone(), page_title);
    root_base.width = width.max(320.0);
    root_base.height = (cursor_y + 48.0).max(400.0);
    let root = Node::Frame(FrameNode {
        base: root_base,
        visual: Visual {
            fills: vec![Paint::Solid {
                color: Color {
                    l: 1.0,
                    c: 0.0,
                    h: 0.0,
                    a: 1.0,
                },
                visible: true,
            }],
            ..Visual::default()
        },
        children: child_ids,
        corner_radius: 0.0,
        clip: true,
        layout: Layout::None,
        gap: 0.0,
        padding: Padding::default(),
        align: Align::Start,
        justify: Justify::Start,
        wrap: 0,
        line_gap: None,
    });
    nodes.insert(0, root);

    Ok(CaptureImport {
        root_id,
        nodes,
        counts,
        dropped,
    })
}

enum HtmlBlock {
    Heading {
        level: u8,
        text: String,
        href: Option<String>,
    },
    Paragraph {
        text: String,
        href: Option<String>,
    },
    Image {
        src: String,
        alt: String,
    },
}

fn extract_title(html: &str) -> Option<String> {
    let start = find_ascii_ci(html, "<title")?;
    let gt = html[start..].find('>')? + start + 1;
    let end = find_ascii_ci(&html[gt..], "</title>")? + gt;
    let text = decode_entities(html[gt..end].trim());
    if text.is_empty() { None } else { Some(text) }
}

fn extract_blocks(html: &str) -> Vec<HtmlBlock> {
    let mut blocks = Vec::new();
    let mut i = 0;
    let bytes = html.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<'
            && let Some(gt) = find_tag_end(html, i)
        {
            let tag_raw = &html[i + 1..gt];
            let name = extract_tag_name(tag_raw);
            if !tag_raw.trim_start().starts_with('/') {
                if name == "img" {
                    let attrs = parse_attrs(tag_raw.trim_start_matches("img"));
                    let src = attrs
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case("src"))
                        .map(|(_, v)| v.clone());
                    let alt = attrs
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case("alt"))
                        .map_or_else(|| "Image".to_owned(), |(_, v)| decode_entities(v));
                    if let Some(s) = src.and_then(|u| sanitize_image_src(&u)) {
                        blocks.push(HtmlBlock::Image { src: s, alt });
                    }
                    i = gt + 1;
                    continue;
                }
                if matches!(
                    name.as_str(),
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "li" | "a"
                ) {
                    let close_pat = format!("</{name}>");
                    if let Some(rel_end) = find_ascii_ci(&html[gt + 1..], &close_pat) {
                        let inner = &html[gt + 1..gt + 1 + rel_end];
                        let text = strip_tags_to_text(inner);
                        let href = if name == "a" {
                            parse_attrs(tag_raw.trim_start_matches('a'))
                                .into_iter()
                                .find(|(k, _)| k.eq_ignore_ascii_case("href"))
                                .and_then(|(_, v)| sanitize_href(&v))
                        } else {
                            None
                        };
                        if !text.is_empty() {
                            if let Some(level_ch) = name.strip_prefix('h')
                                && let Ok(level) = level_ch.parse::<u8>()
                            {
                                blocks.push(HtmlBlock::Heading { level, text, href });
                            } else {
                                blocks.push(HtmlBlock::Paragraph { text, href });
                            }
                        }
                        i = gt + 1 + rel_end + close_pat.len();
                        continue;
                    }
                }
            }
            i = gt + 1;
            continue;
        }
        i += 1;
    }
    blocks
}

fn strip_tags_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

fn resolve_relative(url: &str, base_url: Option<&str>) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("mailto:")
        || trimmed.starts_with("tel:")
        || trimmed.starts_with("data:image/")
    {
        return Some(trimmed.to_owned());
    }
    if let Some(base) = base_url
        && trimmed.starts_with('/')
        && !trimmed.starts_with("//")
        && let Some(scheme_end) = base.find("://")
    {
        let rest = &base[scheme_end + 3..];
        let host_end = rest.find('/').unwrap_or(rest.len());
        return Some(format!("{}{trimmed}", &base[..scheme_end + 3 + host_end]));
    }
    Some(trimmed.to_owned())
}

/// Extracts all `<path d="...">` commands, optional `viewBox`, and first `fill` color from SVG.
fn extract_svg_geometry(
    svg: &str,
    fallback_w: f64,
    fallback_h: f64,
) -> Option<(String, archa_models::ViewBox, Option<String>)> {
    let mut combined = Vec::new();
    let mut first_fill: Option<String> = None;
    let mut cursor = 0;
    while let Some(rel) = find_ascii_ci(&svg[cursor..], "<path") {
        let start = cursor + rel;
        let rest = &svg[start..];
        let Some(gt) = rest.find('>') else { break };
        let attrs = parse_attrs(&rest[5..gt]);
        for (k, v) in attrs {
            if k.eq_ignore_ascii_case("d") && !v.trim().is_empty() {
                combined.push(v.trim().to_owned());
            } else if k.eq_ignore_ascii_case("fill")
                && first_fill.is_none()
                && !v.eq_ignore_ascii_case("none")
            {
                first_fill = Some(v);
            }
        }
        cursor = start + gt + 1;
    }
    if combined.is_empty() {
        return None;
    }
    let view_box = parse_svg_view_box(svg).unwrap_or(archa_models::ViewBox {
        x: 0.0,
        y: 0.0,
        width: fallback_w.max(1.0),
        height: fallback_h.max(1.0),
    });
    Some((combined.join(" "), view_box, first_fill))
}

fn parse_svg_view_box(svg: &str) -> Option<archa_models::ViewBox> {
    let idx = find_ascii_ci(svg, "<svg")?;
    let rest = &svg[idx..];
    let gt = rest.find('>')?;
    let attrs = parse_attrs(&rest[4..gt]);
    let raw = attrs
        .into_iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("viewbox"))?
        .1;
    let nums: Vec<f64> = raw
        .split([',', ' ', '\t', '\n', '\r'])
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f64>().ok())
        .collect();
    if nums.len() == 4 && nums[2] > 0.0 && nums[3] > 0.0 {
        Some(archa_models::ViewBox {
            x: nums[0],
            y: nums[1],
            width: nums[2],
            height: nums[3],
        })
    } else {
        None
    }
}

/// Parses `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(...)`, and `rgba(...)` into OKLCH [`Color`].
#[must_use]
#[allow(clippy::many_single_char_names)]
pub fn parse_css_color(raw: &str) -> Option<Color> {
    let s = raw.trim().to_ascii_lowercase();
    if let Some(hex) = s.strip_prefix('#') {
        let (r, g, b, a) = match hex.len() {
            3 => (
                u8::from_str_radix(&hex[0..1], 16).ok()? * 17,
                u8::from_str_radix(&hex[1..2], 16).ok()? * 17,
                u8::from_str_radix(&hex[2..3], 16).ok()? * 17,
                255,
            ),
            6 => (
                u8::from_str_radix(&hex[0..2], 16).ok()?,
                u8::from_str_radix(&hex[2..4], 16).ok()?,
                u8::from_str_radix(&hex[4..6], 16).ok()?,
                255,
            ),
            8 => (
                u8::from_str_radix(&hex[0..2], 16).ok()?,
                u8::from_str_radix(&hex[2..4], 16).ok()?,
                u8::from_str_radix(&hex[4..6], 16).ok()?,
                u8::from_str_radix(&hex[6..8], 16).ok()?,
            ),
            _ => return None,
        };
        return Some(rgba_to_oklch(
            f64::from(r) / 255.0,
            f64::from(g) / 255.0,
            f64::from(b) / 255.0,
            f64::from(a) / 255.0,
        ));
    }
    if let Some(inner) = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("rgb("))
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let parts: Vec<f64> = inner
            .split([',', '/'])
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse::<f64>().ok())
            .collect();
        if parts.len() >= 3 {
            let a = parts.get(3).copied().unwrap_or(1.0).clamp(0.0, 1.0);
            return Some(rgba_to_oklch(
                (parts[0] / 255.0).clamp(0.0, 1.0),
                (parts[1] / 255.0).clamp(0.0, 1.0),
                (parts[2] / 255.0).clamp(0.0, 1.0),
                a,
            ));
        }
    }
    None
}

fn srgb_to_linear(v: f64) -> f64 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

#[allow(clippy::many_single_char_names)]
fn rgba_to_oklch(r: f64, g: f64, b: f64, a: f64) -> Color {
    let rl = srgb_to_linear(r);
    let gl = srgb_to_linear(g);
    let bl = srgb_to_linear(b);

    let l = (0.412_221_470_8 * rl + 0.536_332_536_3 * gl + 0.051_445_992_9 * bl).cbrt();
    let m = (0.211_903_498_2 * rl + 0.680_699_545_1 * gl + 0.107_396_956_6 * bl).cbrt();
    let s = (0.088_302_461_9 * rl + 0.281_718_837_6 * gl + 0.629_978_700_5 * bl).cbrt();

    let ok_l = 0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s;
    let ok_a = 1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s;
    let ok_b = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s;

    let c = ok_a.hypot(ok_b);
    let mut h = ok_b.atan2(ok_a).to_degrees();
    if h < 0.0 {
        h += 360.0;
    }
    Color {
        l: ok_l.clamp(0.0, 1.0),
        c: c.clamp(0.0, 0.5),
        h: if c < 1e-6 { 0.0 } else { h },
        a: a.clamp(0.0, 1.0),
    }
}

// ---------------------------------------------------------------------------
// Measured page data + CDP driver (`capture-page.js` -> `capture_layout_to_nodes`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CaptureViewportInfo {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CaptureCopyItem {
    pub tag: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CaptureSectionMeta {
    pub i: usize,
    pub name: String,
    pub tag: String,
    #[serde(default)]
    pub id: Option<String>,
    pub path: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub copy: Vec<CaptureCopyItem>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CaptureAssetRef {
    pub url: String,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageCaptureData {
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub lang: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    pub viewport: CaptureViewportInfo,
    pub height: f64,
    #[serde(default)]
    pub sections: Vec<CaptureSectionMeta>,
    #[serde(default)]
    pub tokens: Value,
    #[serde(default)]
    pub assets: Vec<CaptureAssetRef>,
    pub layout: CaptureBox,
    #[serde(default)]
    pub boxes: usize,
    #[serde(default)]
    pub truncated: bool,
}

/// Typed result returned by [`import_capture_via_browser`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImportCaptureResult {
    pub url: String,
    pub title: String,
    pub root_id: Id,
    pub counts: CaptureCounts,
    pub dropped: u32,
}

fn eval_result_value(v: Value) -> Value {
    v.get("result")
        .and_then(|r| r.get("value"))
        .cloned()
        .or_else(|| v.get("value").cloned())
        .unwrap_or(v)
}

/// Navigates `browser` to a validated `http(s)` URL, resizes to `viewport`, runs the Electron
/// `SCROLL_THROUGH` + `CAPTURE_PAGE` measurement scripts, enforces [`MAX_CAPTURE_HTML_BYTES`]
/// **before** reading the serialized JSON, and resets the viewport override afterwards.
#[allow(clippy::too_many_lines)]
pub fn measure_page_via_browser(
    browser: &dyn crate::BrowserControl,
    raw_url: &str,
    viewport: &str,
) -> Result<PageCaptureData> {
    // JS `String.prototype.slice` counts UTF-16 code units, NOT UTF-8 bytes.
    const CHUNK_UNITS: usize = 256 * 1024;
    const MAX_CHUNKS: usize = 64;
    let url = normalize_navigation_url(raw_url).map_err(|reason| ToolError::BadInput {
        tool: "capture",
        reason,
    })?;
    let (vw, vh, mobile) = if viewport == "mobile" {
        (390, 844, true)
    } else {
        (1440, 900, false)
    };
    let _ = browser.run_action(
        "resize",
        &json!({ "width": vw, "height": vh, "mobile": mobile }),
    );
    if let Err(err) = browser.navigate(&url) {
        let _ = browser.run_action("resize", &json!({ "reset": true }));
        return Err(err);
    }
    let _ = browser.run_action("evaluate", &json!({ "expression": CAPTURE_SCROLL_JS }));
    if let Err(err) = browser.run_action("evaluate", &json!({ "expression": CAPTURE_PAGE_JS })) {
        let _ = browser.run_action("resize", &json!({ "reset": true }));
        return Err(err);
    }
    // Read `window.__archaCapture` in bounded UTF-16 code-point-aligned chunks: never split a
    // surrogate pair (if the last code unit is a high surrogate 0xD800..=0xDBFF, step back by 1)
    // because CDP encodes lone surrogates as `\ud8xx` which `serde_json` rejects.
    let mut json_str = String::new();
    let mut offset_utf16 = 0_usize;
    for chunk_idx in 0..=MAX_CHUNKS {
        if chunk_idx == MAX_CHUNKS {
            let _ = browser.run_action(
                "evaluate",
                &json!({ "expression": "delete window.__archaCapture" }),
            );
            let _ = browser.run_action("resize", &json!({ "reset": true }));
            return Err(ToolError::BadInput {
                tool: "capture",
                reason: format!("captured layout exceeded maximum chunk count ({MAX_CHUNKS})"),
            });
        }
        let expr = format!(
            "(() => {{ const s = window.__archaCapture; if (typeof s !== 'string') return ''; const o = {offset_utf16}; let e = Math.min(s.length, o + {CHUNK_UNITS}); if (e > o && e < s.length) {{ const c = s.charCodeAt(e - 1); if (c >= 0xD800 && c <= 0xDBFF) e--; }} return s.slice(o, e); }})()"
        );
        let chunk_val = match browser.run_action("evaluate", &json!({ "expression": expr })) {
            Ok(v) => v,
            Err(err) => {
                let _ = browser.run_action(
                    "evaluate",
                    &json!({ "expression": "delete window.__archaCapture" }),
                );
                let _ = browser.run_action("resize", &json!({ "reset": true }));
                return Err(err);
            }
        };
        let chunk = eval_result_value(chunk_val)
            .as_str()
            .unwrap_or_default()
            .to_owned();
        if chunk.is_empty() {
            break;
        }
        if json_str.len().saturating_add(chunk.len()) > MAX_CAPTURE_HTML_BYTES {
            let _ = browser.run_action(
                "evaluate",
                &json!({ "expression": "delete window.__archaCapture" }),
            );
            let _ = browser.run_action("resize", &json!({ "reset": true }));
            return Err(ToolError::BadInput {
                tool: "capture",
                reason: format!("captured layout exceeds limit (> {MAX_CAPTURE_HTML_BYTES} bytes)"),
            });
        }
        let chunk_units: usize = chunk.chars().map(char::len_utf16).sum();
        if chunk_units > CHUNK_UNITS {
            let _ = browser.run_action(
                "evaluate",
                &json!({ "expression": "delete window.__archaCapture" }),
            );
            let _ = browser.run_action("resize", &json!({ "reset": true }));
            return Err(ToolError::BadInput {
                tool: "capture",
                reason: format!(
                    "browser evaluate returned oversized chunk ({chunk_units} UTF-16 units > {CHUNK_UNITS})"
                ),
            });
        }
        json_str.push_str(&chunk);
        if offset_utf16 == 0 && chunk_units + 1 < CHUNK_UNITS {
            break;
        }
        offset_utf16 = offset_utf16.saturating_add(chunk_units);
    }
    let _ = browser.run_action(
        "evaluate",
        &json!({ "expression": "delete window.__archaCapture" }),
    );
    let _ = browser.run_action("resize", &json!({ "reset": true }));
    let data: PageCaptureData =
        serde_json::from_str(&json_str).map_err(|e| ToolError::BadInput {
            tool: "capture",
            reason: format!("invalid capture layout JSON from browser: {e}"),
        })?;
    if !data.url.trim().is_empty() {
        let _ = normalize_navigation_url(&data.url).map_err(|reason| ToolError::BadInput {
            tool: "capture",
            reason: format!("redirected URL rejected: {reason}"),
        })?;
    }
    Ok(data)
}

/// Runs the full Electron-parity capture-to-layers pipeline into `ctx` with a caller-supplied
/// image mapper (allowing `archa-api` to download remote `http(s)` images into document assets).
#[allow(clippy::too_many_arguments)]
pub fn import_capture_via_browser(
    ctx: &mut ToolContext,
    raw_url: &str,
    viewport: &str,
    section: Option<usize>,
    x: Option<f64>,
    y: Option<f64>,
    name: Option<&str>,
    image_for: &dyn Fn(&str) -> Option<String>,
) -> Result<ImportCaptureResult> {
    let data = measure_page_via_browser(ctx.browser.as_ref(), raw_url, viewport)?;
    let (range, label) = if let Some(sec_idx) = section {
        let sec = sec_idx
            .checked_sub(1)
            .and_then(|i| data.sections.get(i))
            .ok_or_else(|| ToolError::BadInput {
                tool: "import_capture",
                reason: format!(
                    "section {sec_idx}: the {viewport} capture has {} sections",
                    data.sections.len()
                ),
            })?;
        (
            Some((sec.y, sec.y + sec.h)),
            format!(
                "{} · {}",
                if data.title.is_empty() {
                    &data.url
                } else {
                    &data.title
                },
                sec.name
            ),
        )
    } else {
        (
            None,
            if data.title.is_empty() {
                data.url.clone()
            } else {
                data.title.clone()
            },
        )
    };
    let custom_name = name.map(str::trim).filter(|s| !s.is_empty());
    let frame_name = custom_name.map_or_else(
        || format!("{label} ({viewport})").chars().take(200).collect(),
        ToOwned::to_owned,
    );
    let bg = data.tokens.get("background").and_then(Value::as_str);
    let mut imported = capture_layout_to_nodes(
        &data.layout,
        &CaptureImportOptions {
            name: &frame_name,
            range,
            width: data.viewport.width.max(1.0),
            background: bg,
            known_fonts: BUNDLED_FONT_FAMILIES,
            image_for,
        },
    )?;
    if let Some(root) = imported.nodes.first_mut() {
        if let Some(px) = x {
            root.base_mut().x = px;
        }
        if let Some(py) = y {
            root.base_mut().y = py;
        }
    }
    let page_root = active_page_root(ctx.document()?)?;
    let counts = imported.counts.clone();
    let dropped = imported.dropped;
    let (root_id, ops) = imported.into_insert_ops(&page_root)?;
    ctx.apply_ops(&ops)?;
    Ok(ImportCaptureResult {
        url: data.url,
        title: frame_name,
        root_id,
        counts,
        dropped,
    })
}

// ---------------------------------------------------------------------------
// MCP tools: `capture` & `import_capture` (exact Electron v1.20.0 names)
// ---------------------------------------------------------------------------

/// `capture` MCP tool matching Electron v1.20.0: reads tokens, sections, and exact copy from
/// the measured page via `CAPTURE_PAGE_JS`.
pub struct CaptureTool;

impl Tool for CaptureTool {
    fn name(&self) -> &'static str {
        "capture"
    }

    fn description(&self) -> &'static str {
        "Read a web page's design tokens, sections, exact copy, and asset list via the in-app browser (CDP measurement script)."
    }

    fn scope(&self) -> ToolScope {
        ToolScope::Global
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "url": { "type": "string", "minLength": 1, "maxLength": 4000, "description": "Page URL to capture (http/https only)." },
                "section": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Optional 1-based section index." },
                "part": { "type": "string", "enum": ["overview", "section", "copy", "tokens", "html", "layout"], "description": "overview (default) | section | copy | tokens | html | layout." },
                "viewport": { "type": "string", "enum": ["desktop", "mobile"], "description": "Viewport width preset (default desktop 1440x900)." },
                "offset": { "type": "integer", "minimum": 0, "description": "Character offset for paginating html/layout output." },
                "refresh": { "type": "boolean", "description": "Bypass cache and re-capture." }
            },
            "required": ["url"]
        })
    }

    #[allow(clippy::too_many_lines)]
    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        use base64::Engine as _;

        let raw_url =
            input
                .get("url")
                .and_then(Value::as_str)
                .ok_or_else(|| ToolError::BadInput {
                    tool: self.name(),
                    reason: "missing string argument `url`".to_owned(),
                })?;
        let viewport = input
            .get("viewport")
            .and_then(Value::as_str)
            .unwrap_or("desktop");
        let section = input
            .get("section")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok());
        let part = input
            .get("part")
            .and_then(Value::as_str)
            .unwrap_or(if section.is_some() {
                "section"
            } else {
                "overview"
            });
        let offset = input
            .get("offset")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0);
        let data = measure_page_via_browser(ctx.browser.as_ref(), raw_url, viewport)?;
        match part {
            "section" => {
                let sec_idx = section.unwrap_or(1);
                let sec = sec_idx
                    .checked_sub(1)
                    .and_then(|i| data.sections.get(i))
                    .ok_or_else(|| ToolError::BadInput {
                        tool: self.name(),
                        reason: format!(
                            "section {sec_idx}: the {viewport} capture has {} sections",
                            data.sections.len()
                        ),
                    })?;
                Ok(json!({
                    "ok": true,
                    "url": data.url,
                    "title": data.title,
                    "viewport": data.viewport,
                    "section": sec,
                }))
            }
            "tokens" => Ok(json!({
                "ok": true,
                "url": data.url,
                "tokens": data.tokens,
            })),
            "copy" => Ok(json!({
                "ok": true,
                "url": data.url,
                "copy": data.sections.iter().map(|s| json!({
                    "section": s.i + 1,
                    "name": s.name,
                    "items": s.copy,
                })).collect::<Vec<_>>(),
            })),
            "html" => {
                let html = ctx.browser.read_source().unwrap_or_default();
                let safe_html = sanitize_html(&html);
                let slice: String = safe_html.chars().skip(offset).take(30_000).collect();
                Ok(json!({
                    "ok": true,
                    "url": data.url,
                    "offset": offset,
                    "total": safe_html.chars().count(),
                    "html": slice,
                }))
            }
            "layout" => {
                let serialized = serde_json::to_string(&data.layout).unwrap_or_default();
                let slice: String = serialized.chars().skip(offset).take(30_000).collect();
                Ok(json!({
                    "ok": true,
                    "url": data.url,
                    "offset": offset,
                    "total": serialized.chars().count(),
                    "layout": slice,
                }))
            }
            _ => {
                let screenshot_b64 = ctx
                    .browser
                    .screenshot(false)
                    .ok()
                    .filter(|b| !b.is_empty())
                    .map(|b| base64::engine::general_purpose::STANDARD.encode(b));
                Ok(json!({
                    "ok": true,
                    "url": data.url,
                    "title": data.title,
                    "description": data.description,
                    "viewport": data.viewport,
                    "height": data.height,
                    "tokens": data.tokens,
                    "sections": data.sections,
                    "assetsCount": data.assets.len(),
                    "boxes": data.boxes,
                    "truncated": data.truncated,
                    "screenshot": screenshot_b64,
                }))
            }
        }
    }
}

/// `import_capture` MCP tool matching Electron v1.20.0.
/// Runs the Electron DOM/computed-style measurement script via `BrowserControl`, feeds the
/// measured layout JSON into [`capture_layout_to_nodes`], and inserts canvas layers with undo.
pub struct ImportCaptureTool;

impl Tool for ImportCaptureTool {
    fn name(&self) -> &'static str {
        "import_capture"
    }

    fn description(&self) -> &'static str {
        "Turn a captured web page (or one section) into exact canvas layers: validates http(s) URL, measures DOM/computed styles via CDP, and inserts frames, text, images, and vectors onto the active page."
    }

    fn scope(&self) -> ToolScope {
        ToolScope::Document
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "url": { "type": "string", "minLength": 1, "maxLength": 4000, "description": "Page URL to capture (http/https only)." },
                "section": { "type": "integer", "minimum": 1, "maximum": 200, "description": "1-based section to import; default the whole page." },
                "viewport": { "type": "string", "enum": ["desktop", "mobile"], "description": "Viewport width preset (default desktop 1440px)." },
                "x": { "type": "number" },
                "y": { "type": "number" },
                "name": { "type": "string", "maxLength": 200, "description": "Frame name override." }
            },
            "required": ["url"]
        })
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        let raw_url =
            input
                .get("url")
                .and_then(Value::as_str)
                .ok_or_else(|| ToolError::BadInput {
                    tool: self.name(),
                    reason: "missing string argument `url`".to_owned(),
                })?;
        let viewport = input
            .get("viewport")
            .and_then(Value::as_str)
            .unwrap_or("desktop");
        let section = input
            .get("section")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok());
        let x = input.get("x").and_then(Value::as_f64);
        let y = input.get("y").and_then(Value::as_f64);
        let name = input.get("name").and_then(Value::as_str);
        let res = import_capture_via_browser(ctx, raw_url, viewport, section, x, y, name, &|u| {
            sanitize_image_src(u)
        })?;
        Ok(json!({
            "ok": true,
            "url": res.url,
            "title": res.title,
            "rootId": res.root_id,
            "counts": res.counts,
            "dropped": res.dropped
        }))
    }
}

fn active_page_root(doc: &Document) -> Result<Id> {
    doc.pages
        .first()
        .map(|p| p.root_id.clone())
        .ok_or_else(|| ToolError::BadInput {
            tool: "import_capture",
            reason: "document has no pages".to_owned(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BrowserControl;
    use std::sync::{Arc, Mutex};

    struct MockBrowser {
        last_url: Mutex<Option<String>>,
        resized: Mutex<Vec<Value>>,
        payload: String,
    }

    impl BrowserControl for MockBrowser {
        fn navigate(&self, url: &str) -> Result<()> {
            *self.last_url.lock().unwrap() = Some(url.to_owned());
            Ok(())
        }
        fn click(&self, _selector: &str) -> Result<()> {
            Ok(())
        }
        fn type_text(&self, _selector: &str, _text: &str) -> Result<()> {
            Ok(())
        }
        fn screenshot(&self, _full_page: bool) -> Result<Vec<u8>> {
            Ok(Vec::new())
        }
        fn read_source(&self) -> Result<String> {
            Ok(String::new())
        }
        fn run_action(&self, action: &str, input: &Value) -> Result<Value> {
            match action {
                "resize" => {
                    self.resized.lock().unwrap().push(input.clone());
                    Ok(json!({ "ok": true }))
                }
                "evaluate" => {
                    let expr = input
                        .get("expression")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if let Some(after_o) = expr.split("const o = ").nth(1) {
                        let start: usize = after_o
                            .split(';')
                            .next()
                            .unwrap_or("0")
                            .trim()
                            .parse()
                            .unwrap_or(0);
                        let utf16: Vec<u16> = self.payload.encode_utf16().collect();
                        let start = start.min(utf16.len());
                        let mut end = (start + 256 * 1024).min(utf16.len());
                        if end > start
                            && end < utf16.len()
                            && (0xD800..=0xDBFF).contains(&utf16[end - 1])
                        {
                            end -= 1;
                        }
                        let slice = String::from_utf16(&utf16[start..end]).unwrap_or_default();
                        Ok(json!({ "result": { "value": slice } }))
                    } else if expr.contains("delete window.__archaCapture") {
                        Ok(json!({ "result": { "value": true } }))
                    } else if expr.contains("__archaCapture = __out") {
                        Ok(json!({ "result": { "value": self.payload.len() } }))
                    } else {
                        Ok(json!({ "result": { "value": 900 } }))
                    }
                }
                _ => Err(ToolError::BrowserUnavailable),
            }
        }
    }

    #[test]
    fn sanitize_html_strips_scripts_handlers_and_bad_schemes() {
        let dirty = r#"
            <!-- secret comment -->
            <script>alert('xss')</script>
            <style>body{color:red}</style>
            <iframe src="https://evil.test"></iframe>
            <div onclick="steal()" onmouseover="bad()">
              <a href="javascript:alert(1)">Bad</a>
              <a href="https://example.com" onfocus="x()">Good</a>
              <img src="data:text/html,<script>1</script>" onerror="boom()">
              <img src="https://example.com/a.png" alt="Logo" onload="x()">
            </div>
        "#;
        let clean = sanitize_html(dirty);
        assert!(!clean.contains("script"));
        assert!(!clean.contains("alert("));
        assert!(!clean.contains("iframe"));
        assert!(!clean.contains("onclick"));
        assert!(!clean.contains("onerror"));
        assert!(!clean.contains("onload"));
        assert!(!clean.contains("javascript:"));
        assert!(!clean.contains("secret comment"));
        assert!(clean.contains("href=\"https://example.com\""));
        assert!(clean.contains("src=\"https://example.com/a.png\""));
    }

    #[test]
    fn capture_html_rejects_oversized_payload() {
        let big = "a".repeat(MAX_CAPTURE_HTML_BYTES + 1);
        let err = capture_html_to_nodes(&big, "Big", 1440.0, None).unwrap_err();
        assert!(err.to_string().contains("exceeds limit"));
    }

    #[test]
    fn match_font_family_maps_next_and_variable_names() {
        assert_eq!(
            match_font_family("geistSans", BUNDLED_FONT_FAMILIES),
            "Geist"
        );
        assert_eq!(
            match_font_family("__Inter_a1b2c3", BUNDLED_FONT_FAMILIES),
            "Inter"
        );
        assert_eq!(
            match_font_family("Outfit Variable", BUNDLED_FONT_FAMILIES),
            "Outfit"
        );
    }

    #[test]
    fn capture_layout_to_nodes_matches_electron_fixture() {
        let layout: CaptureBox = serde_json::from_value(json!({
            "x": 0, "y": 0, "w": 1440, "h": 700,
            "tag": "body", "fills": [], "strokes": [], "sides": {}, "effects": [],
            "radius": 0, "opacity": 1, "clip": false,
            "children": [
                {
                    "k": "text", "x": 180, "y": 200, "w": 600, "h": 84,
                    "text": "Find your accent with us", "font": "geistSans",
                    "size": 72, "weight": 600, "lh": 1.15, "ls": -2,
                    "color": "#0a0a0a", "align": "left", "lines": 1, "spans": []
                },
                {
                    "k": "img", "x": 180, "y": 40, "w": 32, "h": 32,
                    "src": "https://axen.software/logo.png", "fit": "fit",
                    "radius": 0, "opacity": 1, "alt": "Axen"
                }
            ]
        }))
        .unwrap();

        let imported = capture_layout_to_nodes(
            &layout,
            &CaptureImportOptions {
                name: "Axen · Hero (desktop)",
                range: Some((0.0, 700.0)),
                width: 1440.0,
                background: Some("#ffffff"),
                known_fonts: BUNDLED_FONT_FAMILIES,
                image_for: &|u| {
                    if u == "https://axen.software/logo.png" {
                        Some("asset:images/logo.png".to_owned())
                    } else {
                        None
                    }
                },
            },
        )
        .unwrap();

        assert_eq!(imported.counts.texts, 1);
        assert_eq!(imported.counts.images, 1);
        let text = imported
            .nodes
            .iter()
            .find_map(|n| match n {
                Node::Text(t) => Some(t),
                _ => None,
            })
            .unwrap();
        assert_eq!(text.text, "Find your accent with us");
        assert_eq!(text.font_family, "Geist");
        assert_eq!(text.font_size, 72.0);
        assert_eq!(text.base.x, 180.0);
        assert_eq!(text.base.y, 200.0);
        let img = imported
            .nodes
            .iter()
            .find_map(|n| match n {
                Node::Image(i) => Some(i),
                _ => None,
            })
            .unwrap();
        assert_eq!(img.src, "asset:images/logo.png");
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn import_capture_tool_uses_measured_layout_sections_and_blocks_bad_urls() {
        let payload = json!({
            "url": "https://example.com",
            "title": "Demo Site",
            "viewport": { "width": 1440, "height": 900 },
            "height": 1400,
            "sections": [
                {
                    "i": 0, "name": "Hero", "tag": "section",
                    "path": "body > section:nth-child(1)",
                    "x": 0, "y": 0, "w": 1440, "h": 700,
                    "copy": [{ "tag": "h1", "text": "Hello Measured" }]
                },
                {
                    "i": 1, "name": "Footer", "tag": "footer",
                    "path": "body > footer:nth-child(2)",
                    "x": 0, "y": 700, "w": 1440, "h": 700,
                    "copy": [{ "tag": "p", "text": "Outside section 1" }]
                }
            ],
            "tokens": { "background": "#ffffff" },
            "assets": [{ "url": "https://example.com/hero.png", "kind": "image" }],
            "layout": {
                "x": 0, "y": 0, "w": 1440, "h": 1400, "tag": "body",
                "fills": [{ "type": "solid", "color": "#fafafa" }],
                "strokes": [], "sides": {}, "effects": [],
                "radius": 0, "opacity": 1, "clip": false,
                "children": [
                    {
                        "k": "text", "x": 120, "y": 140, "w": 520, "h": 64,
                        "text": "Hello Measured", "font": "geistSans",
                        "size": 56, "weight": 600, "lh": 1.15, "ls": -1.5,
                        "color": "#0a0a0a", "align": "left", "lines": 1, "spans": []
                    },
                    {
                        "k": "img", "x": 120, "y": 240, "w": 400, "h": 240,
                        "src": "https://example.com/hero.png", "fit": "crop",
                        "radius": 12, "opacity": 1, "alt": "Hero"
                    },
                    {
                        "k": "img", "x": 120, "y": 500, "w": 20, "h": 20,
                        "src": "javascript:alert(1)", "fit": "fit",
                        "radius": 0, "opacity": 1, "alt": "Evil"
                    },
                    {
                        "k": "text", "x": 120, "y": 900, "w": 300, "h": 30,
                        "text": "Outside section 1", "font": "Inter",
                        "size": 16, "weight": 400, "lh": 1.4, "ls": 0,
                        "color": "#333333", "align": "left", "lines": 1, "spans": []
                    }
                ]
            },
            "boxes": 4,
            "truncated": false
        })
        .to_string();
        let browser = Arc::new(MockBrowser {
            last_url: Mutex::new(None),
            resized: Mutex::new(Vec::new()),
            payload,
        });
        let doc = Document::new("Test");
        let mut ctx = ToolContext::new(doc).with_browser(browser.clone());
        let tool = ImportCaptureTool;

        for bad in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "data:text/html,hi",
            "http://169.254.169.254/latest/meta-data/",
            "http://tauri.localhost/",
        ] {
            assert!(
                tool.call(&mut ctx, json!({ "url": bad })).is_err(),
                "must reject {bad}"
            );
        }

        let cap = CaptureTool
            .call(&mut ctx, json!({ "url": "example.com", "section": 1 }))
            .unwrap();
        assert_eq!(cap["ok"], true);
        assert_eq!(cap["section"]["name"], "Hero");

        let res = tool
            .call(
                &mut ctx,
                json!({ "url": "example.com", "section": 1, "viewport": "desktop" }),
            )
            .unwrap();
        assert_eq!(res["ok"], true);
        assert_eq!(res["url"], "https://example.com");
        assert_eq!(res["counts"]["texts"], 1);
        assert_eq!(res["counts"]["images"], 1);
        assert_eq!(res["dropped"], 1);
        assert_eq!(
            browser.last_url.lock().unwrap().as_deref(),
            Some("https://example.com")
        );
        assert_ne!(
            ctx.inverse_ops.len(),
            0,
            "import_capture must record undo ops"
        );
        let doc = ctx.document().unwrap();
        assert!(doc.nodes.values().any(
            |n| matches!(n, Node::Text(t) if t.text == "Hello Measured" && t.font_family == "Geist")
        ));
        assert!(
            !doc.nodes
                .values()
                .any(|n| matches!(n, Node::Text(t) if t.text == "Outside section 1"))
        );
        assert!(
            doc.nodes
                .values()
                .any(|n| matches!(n, Node::Image(i) if i.src == "https://example.com/hero.png"))
        );
        let resizes = browser.resized.lock().unwrap();
        assert!(resizes.iter().any(|r| r["width"] == 1440));
        assert!(resizes.iter().any(|r| r["reset"] == true));
    }

    #[test]
    fn measure_page_rejects_oversized_payload_before_read_and_bad_redirect() {
        let oversized = "x".repeat(MAX_CAPTURE_HTML_BYTES + 10);
        let browser = MockBrowser {
            last_url: Mutex::new(None),
            resized: Mutex::new(Vec::new()),
            payload: oversized,
        };
        let err = measure_page_via_browser(&browser, "https://example.com", "mobile").unwrap_err();
        assert!(err.to_string().contains("exceeds limit"));

        let bad_redirect = json!({
            "url": "http://169.254.169.254/latest/meta-data/",
            "title": "Evil",
            "viewport": { "width": 390, "height": 844 },
            "height": 844,
            "sections": [],
            "tokens": {},
            "assets": [],
            "layout": { "x": 0, "y": 0, "w": 390, "h": 844, "tag": "body", "children": [] }
        })
        .to_string();
        let browser2 = MockBrowser {
            last_url: Mutex::new(None),
            resized: Mutex::new(Vec::new()),
            payload: bad_redirect,
        };
        let err2 =
            measure_page_via_browser(&browser2, "https://example.com", "mobile").unwrap_err();
        assert!(err2.to_string().contains("redirected URL rejected"));
    }

    #[test]
    fn find_ascii_ci_works_without_full_lowercase_copy() {
        assert_eq!(
            find_ascii_ci("Hello <SCRIPT>x</script>", "</SCRIPT>"),
            Some(15)
        );
        assert_eq!(find_ascii_ci("short", "muchlonger"), None);
        assert_eq!(find_ascii_ci("abc", ""), Some(0));
    }

    #[test]
    fn utf16_chunked_read_handles_non_ascii_cjk_arabic_and_emoji_surrogate_pairs() {
        struct Utf16MockBrowser {
            utf16: Vec<u16>,
        }
        impl BrowserControl for Utf16MockBrowser {
            fn navigate(&self, _url: &str) -> Result<()> {
                Ok(())
            }
            fn click(&self, _selector: &str) -> Result<()> {
                Ok(())
            }
            fn type_text(&self, _selector: &str, _text: &str) -> Result<()> {
                Ok(())
            }
            fn screenshot(&self, _full_page: bool) -> Result<Vec<u8>> {
                Ok(Vec::new())
            }
            fn read_source(&self) -> Result<String> {
                Ok(String::new())
            }
            fn run_action(&self, action: &str, input: &Value) -> Result<Value> {
                if action != "evaluate" {
                    return Ok(json!({ "ok": true }));
                }
                let expr = input["expression"].as_str().unwrap_or_default();
                if let Some(after_o) = expr.split("const o = ").nth(1) {
                    let start: usize = after_o.split(';').next().unwrap().trim().parse().unwrap();
                    let start = start.min(self.utf16.len());
                    let mut end = (start + 256 * 1024).min(self.utf16.len());
                    if end > start
                        && end < self.utf16.len()
                        && (0xD800..=0xDBFF).contains(&self.utf16[end - 1])
                    {
                        end -= 1;
                    }
                    let s = String::from_utf16(&self.utf16[start..end]).unwrap();
                    return Ok(json!({ "result": { "value": s } }));
                }
                Ok(json!({ "result": { "value": self.utf16.len() } }))
            }
        }

        // > 256K UTF-16 units with accented Latin (2 UTF-8 bytes/unit), CJK (3 UTF-8 bytes/unit),
        // Arabic (2 UTF-8 bytes/unit), and emoji surrogate pairs (2 UTF-16 units / 4 UTF-8 bytes).
        let text = format!(
            "{}{}{}{}",
            "é".repeat(160_000),
            "日本語".repeat(25_000),
            "مرحبا".repeat(10_000),
            "🚀🎨".repeat(2_000)
        );
        let payload = json!({
            "url": "https://example.com",
            "title": "Multilingual 🚀",
            "viewport": { "width": 1440, "height": 900 },
            "height": 900,
            "sections": [],
            "tokens": { "background": "#ffffff" },
            "assets": [],
            "layout": {
                "x": 0, "y": 0, "w": 1440, "h": 900, "tag": "body",
                "fills": [], "strokes": [], "sides": {}, "effects": [],
                "radius": 0, "opacity": 1, "clip": false,
                "children": [{
                    "k": "text", "x": 10, "y": 10, "w": 500, "h": 40,
                    "text": text, "font": "Inter", "size": 16, "weight": 400,
                    "lh": 1.2, "ls": 0, "color": "#000000", "align": "left",
                    "lines": 1, "spans": []
                }]
            },
            "boxes": 1,
            "truncated": false
        })
        .to_string();
        let utf16: Vec<u16> = payload.encode_utf16().collect();
        assert!(utf16.len() > 256 * 1024, "must span multiple UTF-16 chunks");
        let browser = Utf16MockBrowser { utf16 };
        let data = measure_page_via_browser(&browser, "https://example.com", "desktop").unwrap();
        assert_eq!(data.title, "Multilingual 🚀");
        match &data.layout.children[0] {
            CaptureNode::Text(t) => assert_eq!(t.text, text),
            other => panic!("expected text node, got {other:?}"),
        }
    }

    #[test]
    fn utf16_chunked_read_never_splits_surrogate_pairs_at_boundary() {
        const CHUNK: usize = 256 * 1024;
        struct SurrogateStrictMock {
            utf16: Vec<u16>,
        }
        impl BrowserControl for SurrogateStrictMock {
            fn navigate(&self, _url: &str) -> Result<()> {
                Ok(())
            }
            fn click(&self, _selector: &str) -> Result<()> {
                Ok(())
            }
            fn type_text(&self, _selector: &str, _text: &str) -> Result<()> {
                Ok(())
            }
            fn screenshot(&self, _full_page: bool) -> Result<Vec<u8>> {
                Ok(Vec::new())
            }
            fn read_source(&self) -> Result<String> {
                Ok(String::new())
            }
            fn run_action(&self, action: &str, input: &Value) -> Result<Value> {
                if action != "evaluate" {
                    return Ok(json!({ "ok": true }));
                }
                let expr = input["expression"].as_str().unwrap_or_default();
                if let Some(after_o) = expr.split("const o = ").nth(1) {
                    let o: usize = after_o.split(';').next().unwrap().trim().parse().unwrap();
                    let mut e = (o + CHUNK).min(self.utf16.len());
                    if e > o
                        && e < self.utf16.len()
                        && expr.contains("0xD800")
                        && (0xD800..=0xDBFF).contains(&self.utf16[e - 1])
                    {
                        e -= 1;
                    }
                    // Fail loudly just like CDP + serde_json if a surrogate pair was split.
                    let s = String::from_utf16(&self.utf16[o..e])
                        .expect("chunk must not split a UTF-16 surrogate pair");
                    return Ok(json!({ "result": { "value": s } }));
                }
                Ok(json!({ "result": { "value": self.utf16.len() } }))
            }
        }

        // Measure prefix length so the first `🚀` surrogate pair lands at UTF-16 index CHUNK - 1
        // (straddling CHUNK - 1 / CHUNK), followed by consecutive emoji pairs.
        let make_payload = |pad_len: usize| {
            let text = format!("{}🚀🎨🔥🚀", "a".repeat(pad_len));
            json!({
                "url": "https://example.com",
                "title": "Boundary Emoji 🚀",
                "viewport": { "width": 1440, "height": 900 },
                "height": 900,
                "sections": [],
                "tokens": { "background": "#ffffff" },
                "assets": [],
                "layout": {
                    "x": 0, "y": 0, "w": 1440, "h": 900, "tag": "body",
                    "fills": [], "strokes": [], "sides": {}, "effects": [],
                    "radius": 0, "opacity": 1, "clip": false,
                    "children": [{
                        "k": "text", "x": 10, "y": 10, "w": 500, "h": 40,
                        "text": text, "font": "Inter", "size": 16, "weight": 400,
                        "lh": 1.2, "ls": 0, "color": "#000000", "align": "left",
                        "lines": 1, "spans": []
                    }]
                },
                "boxes": 1,
                "truncated": false
            })
            .to_string()
        };
        let base = make_payload(0);
        let emoji_pos = base
            .encode_utf16()
            .position(|u| u == 0xD83D)
            .expect("first high surrogate");
        let pad_len = CHUNK - 1 - emoji_pos;
        let payload = make_payload(pad_len);
        let utf16: Vec<u16> = payload.encode_utf16().collect();
        // Confirm the surrogate pair straddles the exact chunk boundary.
        assert_eq!(utf16[CHUNK - 1], 0xD83D);
        assert_eq!(utf16[CHUNK], 0xDE80);

        let browser = SurrogateStrictMock { utf16 };
        let data = measure_page_via_browser(&browser, "https://example.com", "desktop").unwrap();
        assert_eq!(data.title, "Boundary Emoji 🚀");
        match &data.layout.children[0] {
            CaptureNode::Text(t) => assert!(t.text.ends_with("🚀🎨🔥🚀")),
            other => panic!("expected text node, got {other:?}"),
        }
    }

    #[test]
    fn svg_capture_does_not_persist_raw_meta_svg() {
        let layout: CaptureBox = serde_json::from_value(json!({
            "x": 0, "y": 0, "w": 100, "h": 100, "tag": "div",
            "fills": [], "strokes": [], "sides": {}, "effects": [],
            "radius": 0, "opacity": 1, "clip": false,
            "children": [{
                "k": "svg", "x": 0, "y": 0, "w": 24, "h": 24, "opacity": 1,
                "svg": r##"<svg/onload=alert(1) viewBox="0 0 24 24"><svg:script>x()</svg:script><path d="M0 0 L10 10" fill="#ff0000"/></svg>"##
            }]
        }))
        .unwrap();
        let imported = capture_layout_to_nodes(
            &layout,
            &CaptureImportOptions {
                name: "SVG Test",
                range: None,
                width: 100.0,
                background: None,
                known_fonts: BUNDLED_FONT_FAMILIES,
                image_for: &|_| None,
            },
        )
        .unwrap();
        let path_node = imported
            .nodes
            .iter()
            .find_map(|n| match n {
                Node::Path(p) => Some(p),
                _ => None,
            })
            .expect("path node extracted");
        assert_eq!(path_node.d, "M0 0 L10 10");
        assert!(!path_node.base.meta.contains_key("svg"));
    }
}
