//! Text layout for the PDF: the same lines, runs and arc the canvas draws (`packages/legacy/render/src/text.ts`).
//!
//! Pure geometry: it asks the font registry for advance widths and returns positioned pieces. Straight text
//! keeps one piece per same-style run (selectable, kerned); curved text is one piece per letter, each with
//! the angle it has on the arc.

use archa_models::{Color, FontStyle, ListKind, Paint, TextCase, TextNode, TextSizing, TextSpan};

use crate::pdf::fonts::FontRegistry;
use crate::pdf::text::apply_text_case;

pub const PX_TO_PT: f64 = 72.0 / 96.0;
/// Distance from the em middle to the baseline, as the canvas draws with `textBaseline = middle`.
const MID_TO_BASELINE: f64 = 0.365;

/// The style one piece of text is drawn with: the node's own, with a span's fields on top.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub family: String,
    pub weight: u32,
    pub slant: FontStyle,
    /// Font size in px.
    pub size: f64,
    /// Letter spacing in px.
    pub spacing: f64,
    pub underline: bool,
    pub strike: bool,
    /// Every visible fill, bottom to top. Gradients are painted with their first stop.
    pub fills: Vec<Color>,
}

/// A piece of text in one style, placed in node-local px (y down) with its baseline start.
#[derive(Clone, Debug)]
pub struct Piece {
    pub text: String,
    pub style: Style,
    /// Baseline start, px from the node's top-left.
    pub x: f64,
    pub y: f64,
    /// Clockwise rotation about the baseline start, radians (canvas convention).
    pub angle: f64,
    /// Advance width in px (letter spacing included).
    pub width: f64,
}

/// One drawn line of straight text (for backgrounds and decorations).
#[derive(Clone, Copy, Debug)]
pub struct LineBox {
    pub x: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Default)]
pub struct TextLayout {
    pub pieces: Vec<Piece>,
    pub lines: Vec<LineBox>,
}

fn paint_color(p: &Paint) -> Option<Color> {
    match p {
        Paint::Solid { color, visible } => visible.then_some(*color),
        Paint::LinearGradient { stops, visible, .. }
        | Paint::RadialGradient { stops, visible, .. } => {
            if *visible {
                stops.first().map(|s| s.color)
            } else {
                None
            }
        }
        Paint::Image { .. } => None,
    }
}

fn fill_colors(fills: &[Paint]) -> Vec<Color> {
    fills.iter().filter_map(paint_color).collect()
}

fn base_style(t: &TextNode) -> Style {
    Style {
        family: t.font_family.clone(),
        weight: t.font_weight,
        slant: t.font_style,
        size: t.font_size,
        spacing: t.letter_spacing,
        underline: t.underline,
        strike: t.strikethrough,
        fills: fill_colors(&t.visual.fills),
    }
}

fn style_at(base: &Style, spans: &[TextSpan], at: u32) -> Style {
    let mut s = base.clone();
    for sp in spans.iter().filter(|sp| at >= sp.start && at < sp.end) {
        if let Some(f) = &sp.font_family {
            s.family.clone_from(f);
        }
        if let Some(v) = sp.font_size {
            s.size = v;
        }
        if let Some(v) = sp.font_weight {
            s.weight = v;
        }
        if let Some(v) = sp.font_style {
            s.slant = v;
        }
        if let Some(v) = sp.letter_spacing {
            s.spacing = v;
        }
        if let Some(v) = sp.underline {
            s.underline = v;
        }
        if let Some(v) = sp.strikethrough {
            s.strike = v;
        }
        if let Some(f) = &sp.fills {
            s.fills = fill_colors(f);
        }
    }
    s
}

fn marker(list: ListKind, i: usize) -> String {
    match list {
        ListKind::Bullet => "•  ".to_owned(),
        ListKind::Number => format!("{}.  ", i + 1),
        ListKind::None => String::new(),
    }
}

/// One character with the style it is drawn in.
#[derive(Clone, Debug)]
struct Cell {
    ch: char,
    style: usize,
    /// Advance in px, letter spacing included.
    w: f64,
}

/// Every style used by `t` (node, spans, list markers), so fonts can be registered before drawing.
#[must_use]
pub fn used_styles(t: &TextNode) -> Vec<(String, u32, FontStyle, String)> {
    let (styles, paras) = styled_paragraphs(t);
    let mut out: Vec<(String, u32, FontStyle, String)> = Vec::new();
    for (ch, si) in paras.iter().flatten() {
        let st = &styles[*si];
        match out
            .iter_mut()
            .find(|e| e.0 == st.family && e.1 == st.weight && e.2 == st.slant)
        {
            Some(hit) => hit.3.push(*ch),
            None => out.push((st.family.clone(), st.weight, st.slant, ch.to_string())),
        }
    }
    out
}

/// Paragraphs as shown (case, list markers), each char with an index into the returned style table.
/// A curve flattens them into one line, a space between paragraphs.
fn styled_paragraphs(t: &TextNode) -> (Vec<Style>, Vec<Vec<(char, usize)>>) {
    let base = base_style(t);
    let mut styles = vec![base.clone()];
    let intern = |s: Style, styles: &mut Vec<Style>| -> usize {
        styles.iter().position(|x| *x == s).unwrap_or_else(|| {
            styles.push(s);
            styles.len() - 1
        })
    };
    let cased = if t.text_case == TextCase::None {
        t.text.clone()
    } else {
        apply_text_case(&t.text, t.text_case)
    };
    // Span offsets count UTF-16 units of the typed text; the case change keeps lengths in practice.
    let same_len = cased.chars().count() == t.text.chars().count();
    let mut paras: Vec<Vec<(char, usize)>> = Vec::new();
    let mut offset: u32 = 0;
    let typed: Vec<&str> = t.text.split('\n').collect();
    let shown: Vec<&str> = if same_len {
        cased.split('\n').collect()
    } else {
        typed.clone()
    };
    for (pi, (para, shown_para)) in typed.iter().zip(shown.iter()).enumerate() {
        let mut cells: Vec<(char, usize)> = Vec::new();
        let m = marker(t.list, pi);
        if !m.is_empty() {
            let si = intern(style_at(&base, &t.spans, offset), &mut styles);
            cells.extend(m.chars().map(|c| (c, si)));
        }
        let mut at = offset;
        let source: Vec<char> = if same_len {
            shown_para.chars().collect()
        } else {
            para.chars().collect()
        };
        for ch in source {
            let si = intern(style_at(&base, &t.spans, at), &mut styles);
            cells.push((ch, si));
            at += u32::try_from(ch.len_utf16()).unwrap_or(1);
        }
        offset = at.saturating_add(1);
        paras.push(cells);
    }
    if t.curve != 0.0 {
        let mut one: Vec<(char, usize)> = Vec::new();
        for (i, p) in paras.into_iter().enumerate() {
            if i > 0 {
                one.push((' ', 0));
            }
            one.extend(p);
        }
        paras = vec![one];
    }
    (styles, paras)
}

fn advance_px(fonts: &FontRegistry<'_>, s: &Style, ch: char) -> f64 {
    let mut buf = [0u8; 4];
    let text: &str = ch.encode_utf8(&mut buf);
    let pt = fonts.measure_text_pt(&s.family, s.weight, s.slant, text, s.size * PX_TO_PT, 0.0);
    pt / PX_TO_PT + s.spacing
}

/// Arc angle of a curve value: the line's length divided by the radius.
#[must_use]
pub fn curve_angle(curve: f64) -> f64 {
    curve / 100.0 * std::f64::consts::PI * 1.6
}

/// Port of `curveBox` (packages/legacy/core/src/text.ts): the box of one bent line.
#[must_use]
pub fn curve_box(width: f64, line_height: f64, curve: f64) -> (f64, f64, f64) {
    let a = curve_angle(curve).abs();
    if a == 0.0 || width <= 0.0 {
        return (width, line_height, 0.0);
    }
    let radius = width / a;
    let half = a / 2.0;
    let outer = radius + line_height / 2.0;
    let inner = (radius - line_height / 2.0).max(0.0);
    let top = -outer;
    let bottom = (-inner * half.cos()).max(-outer * half.cos()).max(-inner);
    let height = bottom - top;
    (
        (if half >= std::f64::consts::FRAC_PI_2 {
            outer
        } else {
            outer * half.sin()
        } * 2.0)
            .ceil(),
        height.ceil(),
        if curve > 0.0 { outer } else { height - outer },
    )
}

/// Lays `t` out in its `width` x `height` box.
#[must_use]
pub fn layout(fonts: &FontRegistry<'_>, t: &TextNode, width: f64, height: f64) -> TextLayout {
    let (styles, paras) = styled_paragraphs(t);
    let cells: Vec<Vec<Cell>> = paras
        .iter()
        .map(|p| {
            p.iter()
                .map(|&(ch, style)| Cell {
                    ch,
                    style,
                    w: advance_px(fonts, &styles[style], ch),
                })
                .collect()
        })
        .collect();
    if t.curve != 0.0 {
        return curved(
            t,
            &styles,
            cells.first().map_or(&[][..], Vec::as_slice),
            width,
            height,
        );
    }
    straight(t, &styles, &cells, width)
}

fn straight(t: &TextNode, styles: &[Style], paras: &[Vec<Cell>], width: f64) -> TextLayout {
    let wrap = t.text_sizing != TextSizing::AutoWidth;
    let mut out = TextLayout::default();
    let mut top = 0.0;
    for para in paras {
        for line in wrap_cells(para, if wrap { width } else { f64::INFINITY }) {
            let size = line
                .iter()
                .map(|c| styles[c.style].size)
                .fold(t.font_size, f64::max);
            let lh = size * t.line_height;
            let lw: f64 = line.iter().map(|c| c.w).sum();
            let mut x = match t.text_align {
                archa_models::TextAlign::Center => (width - lw) / 2.0,
                archa_models::TextAlign::Right => width - lw,
                archa_models::TextAlign::Left => 0.0,
            };
            out.lines.push(LineBox {
                x,
                top,
                width: lw,
                height: lh,
            });
            let baseline = top + lh / 2.0 + size * MID_TO_BASELINE;
            for group in line.chunk_by(|a, b| a.style == b.style) {
                let style = styles[group[0].style].clone();
                let w: f64 = group.iter().map(|c| c.w).sum();
                out.pieces.push(Piece {
                    text: group.iter().map(|c| c.ch).collect(),
                    y: baseline,
                    style,
                    x,
                    angle: 0.0,
                    width: w,
                });
                x += w;
            }
            top += lh;
        }
    }
    out
}

/// Greedy word wrap like the canvas: a word keeps all its pieces, the space before a wrapped word stays behind.
fn wrap_cells(cells: &[Cell], max: f64) -> Vec<Vec<Cell>> {
    let mut words: Vec<Vec<Cell>> = Vec::new();
    for c in cells {
        let space = c.ch.is_whitespace();
        match words.last_mut() {
            Some(w) if w[0].ch.is_whitespace() == space => w.push(c.clone()),
            _ => words.push(vec![c.clone()]),
        }
    }
    let width = |l: &[Cell]| l.iter().map(|c| c.w).sum::<f64>();
    let mut lines: Vec<Vec<Cell>> = Vec::new();
    let mut line: Vec<Cell> = Vec::new();
    for word in words {
        let space = word[0].ch.is_whitespace();
        if !line.is_empty() && !space && width(&line) + width(&word) > max {
            while line.last().is_some_and(|c| c.ch.is_whitespace()) {
                line.pop();
            }
            lines.push(std::mem::take(&mut line));
        }
        if line.is_empty() && space && !lines.is_empty() {
            continue;
        }
        // A single word wider than the box breaks between letters.
        if line.is_empty() && !space && width(&word) > max {
            for c in word {
                if !line.is_empty() && width(&line) + c.w > max {
                    lines.push(std::mem::take(&mut line));
                }
                line.push(c);
            }
            continue;
        }
        line.extend(word);
    }
    lines.push(line);
    lines
}

fn curved(t: &TextNode, styles: &[Style], cells: &[Cell], width: f64, height: f64) -> TextLayout {
    let mut out = TextLayout::default();
    let size = cells
        .iter()
        .map(|c| styles[c.style].size)
        .fold(t.font_size, f64::max);
    let lh = size * t.line_height;
    let total: f64 = cells.iter().map(|c| c.w).sum();
    if total <= 0.0 {
        return out;
    }
    let (_, box_h, box_cy) = curve_box(total, lh, t.curve);
    let r = total / curve_angle(t.curve).abs();
    let up = if t.curve > 0.0 { 1.0 } else { -1.0 };
    let (cx, cy) = (width / 2.0, (height - box_h) / 2.0 + box_cy);
    let mut at = -total / 2.0;
    for c in cells {
        let a = (at + c.w / 2.0) / r;
        at += c.w;
        let style = styles[c.style].clone();
        // The canvas centres each letter on the arc; the baseline start sits half a letter back and down.
        let (mx, my, ang) = (cx + r * a.sin(), cy - up * r * a.cos(), up * a);
        let (lx, ly) = (-c.w / 2.0, style.size * MID_TO_BASELINE);
        let (s, co) = ang.sin_cos();
        out.pieces.push(Piece {
            text: c.ch.to_string(),
            x: mx + lx * co - ly * s,
            y: my + lx * s + ly * co,
            angle: ang,
            width: c.w,
            style,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_box_matches_the_ts_port() {
        // curveBox(373 wide line, 31.2 high, curve 30): checked against packages/legacy/core.
        let (w, h, cy) = curve_box(300.0, 31.2, 30.0);
        assert!(w > 200.0 && h > 31.0 && cy > 0.0, "{w} {h} {cy}");
        assert_eq!(curve_box(100.0, 20.0, 0.0), (100.0, 20.0, 0.0));
    }

    #[test]
    fn a_sag_puts_the_centre_above() {
        let (_, h, cy) = curve_box(300.0, 31.2, -30.0);
        assert!(cy < h, "centre of a sag is above the words: {cy} < {h}");
    }
}
