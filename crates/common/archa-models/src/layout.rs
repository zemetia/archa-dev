//! Deterministic flexbox/grid auto-layout ported from Electron's `packages/legacy/core/src/layout.ts`.
//!
//! Runs inside [`crate::apply_ops`] so Rust/MCP reads, exports, and the persisted store always carry up-to-date
//! child positions and frame sizes. Note: font glyph metrics are not bundled in `archa-models` yet, so text
//! sizing keeps the node's existing `width`/`height` except when stretched on the horizontal axis by `fill`.

use archa_core::Id;

use crate::{Align, Document, Justify, Layout, Node, Padding, SizingMode};

/// Runs auto-layout top-down across every page root in the document.
pub fn run_layout(doc: &mut Document) {
    let roots: Vec<Id> = doc.pages.iter().map(|p| p.root_id.clone()).collect();
    for root in roots {
        layout_node(doc, &root);
    }
}

fn layout_node(doc: &mut Document, id: &Id) {
    let children: Vec<Id> = doc
        .nodes
        .get(id)
        .map(|n| n.children().to_vec())
        .unwrap_or_default();
    for child in &children {
        layout_node(doc, child);
    }
    let is_auto_frame = matches!(
        doc.nodes.get(id),
        Some(Node::Frame(frame)) if frame.layout != Layout::None
    );
    if is_auto_frame {
        layout_frame(doc, id);
    }
}

fn round(n: f64) -> f64 {
    (n * 100.0).round() / 100.0
}

fn count_f64(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

#[derive(Clone)]
struct ChildInfo {
    id: Id,
    width: f64,
    height: f64,
    horiz: SizingMode,
    vert: SizingMode,
    is_auto_frame: bool,
}

impl ChildInfo {
    fn from_node(n: &Node) -> Self {
        let base = n.base();
        Self {
            id: base.id.clone(),
            width: base.width,
            height: base.height,
            horiz: base.sizing.horizontal,
            vert: base.sizing.vertical,
            is_auto_frame: matches!(n, Node::Frame(frame) if frame.layout != Layout::None),
        }
    }

    const fn main(&self, row: bool) -> f64 {
        if row { self.width } else { self.height }
    }

    const fn cross(&self, row: bool) -> f64 {
        if row { self.height } else { self.width }
    }

    const fn main_sizing(&self, row: bool) -> SizingMode {
        if row { self.horiz } else { self.vert }
    }

    const fn cross_sizing(&self, row: bool) -> SizingMode {
        if row { self.vert } else { self.horiz }
    }

    fn set_main(&mut self, row: bool, value: f64) {
        if row {
            self.width = value;
        } else {
            self.height = value;
        }
    }

    fn set_cross(&mut self, row: bool, value: f64) {
        if row {
            self.height = value;
        } else {
            self.width = value;
        }
    }
}

struct FrameParams {
    row: bool,
    gap: f64,
    line_gap: f64,
    wrap: usize,
    align: Align,
    justify: Justify,
    padding: Padding,
    horiz: SizingMode,
    vert: SizingMode,
    width: f64,
    height: f64,
    child_ids: Vec<Id>,
}

impl FrameParams {
    fn from_doc(doc: &Document, frame_id: &Id) -> Option<Self> {
        let Some(Node::Frame(frame)) = doc.nodes.get(frame_id) else {
            return None;
        };
        if frame.layout == Layout::None {
            return None;
        }
        Some(Self {
            row: frame.layout == Layout::Row,
            gap: frame.gap,
            line_gap: frame.line_gap.unwrap_or(frame.gap),
            wrap: frame.wrap as usize,
            align: frame.align,
            justify: frame.justify,
            padding: frame.padding,
            horiz: frame.base.sizing.horizontal,
            vert: frame.base.sizing.vertical,
            width: frame.base.width,
            height: frame.base.height,
            child_ids: frame.children.clone(),
        })
    }

    const fn pad_main_start(&self) -> f64 {
        if self.row {
            self.padding.left
        } else {
            self.padding.top
        }
    }

    fn pad_main(&self) -> f64 {
        if self.row {
            self.padding.left + self.padding.right
        } else {
            self.padding.top + self.padding.bottom
        }
    }

    const fn pad_cross_start(&self) -> f64 {
        if self.row {
            self.padding.top
        } else {
            self.padding.left
        }
    }

    fn pad_cross(&self) -> f64 {
        if self.row {
            self.padding.top + self.padding.bottom
        } else {
            self.padding.left + self.padding.right
        }
    }
}

fn set_main(doc: &mut Document, id: &Id, row: bool, value: f64) {
    if let Some(node) = doc.nodes.get_mut(id) {
        let base = node.base_mut();
        if row {
            base.width = round(value);
        } else {
            base.height = round(value);
        }
    }
}

fn set_cross(doc: &mut Document, id: &Id, row: bool, value: f64) {
    if let Some(node) = doc.nodes.get_mut(id) {
        let base = node.base_mut();
        if row {
            base.height = round(value);
        } else {
            base.width = round(value);
        }
    }
}

fn set_pos(doc: &mut Document, id: &Id, row: bool, main_pos: f64, cross_pos: f64) {
    if let Some(node) = doc.nodes.get_mut(id) {
        let base = node.base_mut();
        if row {
            base.x = round(main_pos);
            base.y = round(cross_pos);
        } else {
            base.y = round(main_pos);
            base.x = round(cross_pos);
        }
    }
}

fn visible_flow_kids(doc: &Document, child_ids: &[Id]) -> Vec<ChildInfo> {
    child_ids
        .iter()
        .filter_map(|cid| doc.nodes.get(cid))
        .filter(|n| n.base().visible && !n.base().absolute)
        .map(ChildInfo::from_node)
        .collect()
}

fn layout_frame(doc: &mut Document, frame_id: &Id) {
    let Some(mut params) = FrameParams::from_doc(doc, frame_id) else {
        return;
    };
    if params.wrap > 0 {
        layout_grid(doc, frame_id, &mut params);
        return;
    }
    let row = params.row;
    let pad_main = params.pad_main();
    let pad_cross = params.pad_cross();
    let frame_main_sizing = if row { params.horiz } else { params.vert };
    let frame_cross_sizing = if row { params.vert } else { params.horiz };

    let mut kids = visible_flow_kids(doc, &params.child_ids);
    let gaps = count_f64(kids.len().saturating_sub(1)) * params.gap;

    // Cross-axis fill first when the frame's cross size is known, so nested frames settle before measuring.
    if frame_cross_sizing != SizingMode::Hug {
        let known = ((if row { params.height } else { params.width }) - pad_cross).max(0.0);
        for kid in &kids {
            if kid.cross_sizing(row) == SizingMode::Fill {
                set_cross(doc, &kid.id, row, known);
                if kid.is_auto_frame {
                    layout_frame(doc, &kid.id);
                }
            }
        }
        kids = visible_flow_kids(doc, &params.child_ids);
    }

    let fixed_main: f64 = kids
        .iter()
        .filter(|kid| kid.main_sizing(row) != SizingMode::Fill)
        .map(|kid| kid.main(row))
        .sum();
    if frame_main_sizing == SizingMode::Hug {
        let next_main = round(fixed_main + gaps + pad_main);
        set_main(doc, frame_id, row, next_main);
        if row {
            params.width = next_main;
        } else {
            params.height = next_main;
        }
    }
    if frame_cross_sizing == SizingMode::Hug {
        let max_cross = kids
            .iter()
            .filter(|kid| kid.cross_sizing(row) != SizingMode::Fill)
            .map(|kid| kid.cross(row))
            .fold(0.0_f64, f64::max);
        let next_cross = round(max_cross + pad_cross);
        set_cross(doc, frame_id, row, next_cross);
        if row {
            params.height = next_cross;
        } else {
            params.width = next_cross;
        }
    }

    let inner_main = ((if row { params.width } else { params.height }) - pad_main).max(0.0);
    let inner_cross = ((if row { params.height } else { params.width }) - pad_cross).max(0.0);
    apply_flex_fillers(
        doc,
        row,
        &mut kids,
        inner_main,
        inner_cross,
        fixed_main,
        gaps,
    );
    place_flex_kids(doc, &params, &kids, inner_main, inner_cross, gaps);

    // Top-down pass: a child frame that just received a fill size lays out its own children again.
    for kid in &kids {
        if kid.is_auto_frame
            && (kid.main_sizing(row) == SizingMode::Fill
                || kid.cross_sizing(row) == SizingMode::Fill)
        {
            layout_frame(doc, &kid.id);
        }
    }
}

fn apply_flex_fillers(
    doc: &mut Document,
    row: bool,
    kids: &mut [ChildInfo],
    inner_main: f64,
    inner_cross: f64,
    fixed_main: f64,
    gaps: f64,
) {
    let filler_count = kids
        .iter()
        .filter(|kid| kid.main_sizing(row) == SizingMode::Fill)
        .count();
    let share = if filler_count > 0 {
        (inner_main - fixed_main - gaps).max(0.0) / count_f64(filler_count)
    } else {
        0.0
    };
    for kid in kids {
        if kid.main_sizing(row) == SizingMode::Fill {
            set_main(doc, &kid.id, row, share);
            kid.set_main(row, round(share));
        }
        if kid.cross_sizing(row) == SizingMode::Fill {
            set_cross(doc, &kid.id, row, inner_cross);
            kid.set_cross(row, round(inner_cross));
        }
    }
}

fn place_flex_kids(
    doc: &mut Document,
    params: &FrameParams,
    kids: &[ChildInfo],
    inner_main: f64,
    inner_cross: f64,
    gaps: f64,
) {
    let row = params.row;
    let used: f64 = kids.iter().map(|kid| kid.main(row)).sum::<f64>() + gaps;
    let free = (inner_main - used).max(0.0);
    let mut cursor = params.pad_main_start();
    let mut gap = params.gap;
    match params.justify {
        Justify::Center => cursor += free / 2.0,
        Justify::End => cursor += free,
        Justify::SpaceBetween if kids.len() > 1 => {
            gap += free / count_f64(kids.len() - 1);
        }
        Justify::SpaceAround if !kids.is_empty() => {
            let count = count_f64(kids.len());
            cursor += free / count / 2.0;
            gap += free / count;
        }
        Justify::Start | Justify::SpaceBetween | Justify::SpaceAround => {}
    }

    let pad_cross_start = params.pad_cross_start();
    for kid in kids {
        let cross_free = inner_cross - kid.cross(row);
        let cross_pos = pad_cross_start
            + match params.align {
                Align::Start => 0.0,
                Align::Center => cross_free / 2.0,
                Align::End => cross_free,
            };
        set_pos(doc, &kid.id, row, cursor, cross_pos);
        cursor += kid.main(row) + gap;
    }
}

fn layout_grid(doc: &mut Document, frame_id: &Id, params: &mut FrameParams) {
    let row = params.row;
    let per = params.wrap;
    let pad_main = params.pad_main();
    let pad_cross = params.pad_cross();
    let frame_main_sizing = if row { params.horiz } else { params.vert };
    let frame_cross_sizing = if row { params.vert } else { params.horiz };
    let frame_main = if row { params.width } else { params.height };

    let mut kids = visible_flow_kids(doc, &params.child_ids);
    let cols = per.min(kids.len()).max(1);

    let track: Vec<f64> = if frame_main_sizing == SizingMode::Hug {
        let widths: Vec<f64> = (0..cols)
            .map(|col_idx| {
                kids.iter()
                    .enumerate()
                    .filter(|(idx, kid)| {
                        idx % per == col_idx && kid.main_sizing(row) != SizingMode::Fill
                    })
                    .map(|(_, kid)| kid.main(row))
                    .fold(0.0_f64, f64::max)
            })
            .collect();
        let sum: f64 = widths.iter().sum();
        let next_main = round(sum + params.gap * count_f64(cols.saturating_sub(1)) + pad_main);
        set_main(doc, frame_id, row, next_main);
        widths
    } else {
        let share = ((frame_main - pad_main - params.gap * count_f64(per.saturating_sub(1)))
            / count_f64(per))
        .max(0.0);
        vec![share; per]
    };

    for (idx, kid) in kids.iter_mut().enumerate() {
        if kid.main_sizing(row) == SizingMode::Fill {
            let track_size = track[idx % per];
            set_main(doc, &kid.id, row, track_size);
            kid.set_main(row, round(track_size));
        }
    }
    for kid in &kids {
        if kid.is_auto_frame && kid.main_sizing(row) == SizingMode::Fill {
            layout_frame(doc, &kid.id);
        }
    }

    let lines: Vec<Vec<usize>> = (0..kids.len())
        .step_by(per)
        .map(|start| (start..(start + per).min(kids.len())).collect())
        .collect();
    let depth = size_grid_lines(doc, row, &mut kids, &lines);

    if frame_cross_sizing == SizingMode::Hug {
        let total_depth: f64 = depth.iter().sum();
        let next_cross = round(
            total_depth + params.line_gap * count_f64(lines.len().saturating_sub(1)) + pad_cross,
        );
        set_cross(doc, frame_id, row, next_cross);
    }

    place_grid_kids(doc, params, &kids, &lines, &track, &depth);
}

fn size_grid_lines(
    doc: &mut Document,
    row: bool,
    kids: &mut [ChildInfo],
    lines: &[Vec<usize>],
) -> Vec<f64> {
    let depth: Vec<f64> = lines
        .iter()
        .map(|line| {
            line.iter()
                .map(|&idx| &kids[idx])
                .filter(|kid| kid.cross_sizing(row) != SizingMode::Fill)
                .map(|kid| kid.cross(row))
                .fold(0.0_f64, f64::max)
        })
        .collect();
    for (line_idx, line) in lines.iter().enumerate() {
        for &idx in line {
            let kid = &mut kids[idx];
            if kid.cross_sizing(row) == SizingMode::Fill {
                set_cross(doc, &kid.id, row, depth[line_idx]);
                kid.set_cross(row, round(depth[line_idx]));
                if kid.is_auto_frame {
                    layout_frame(doc, &kid.id);
                }
            }
        }
    }
    depth
}

fn place_grid_kids(
    doc: &mut Document,
    params: &FrameParams,
    kids: &[ChildInfo],
    lines: &[Vec<usize>],
    track: &[f64],
    depth: &[f64],
) {
    let row = params.row;
    let mut cross_cursor = params.pad_cross_start();
    for (line_idx, line) in lines.iter().enumerate() {
        let mut main_cursor = params.pad_main_start();
        for (col_idx, &idx) in line.iter().enumerate() {
            let kid = &kids[idx];
            let cell = track.get(col_idx).copied().unwrap_or(0.0);
            let free = (cell - kid.main(row)).max(0.0);
            let cross_free = (depth[line_idx] - kid.cross(row)).max(0.0);
            let main_pos = main_cursor
                + match params.justify {
                    Justify::Center => free / 2.0,
                    Justify::End => free,
                    Justify::Start | Justify::SpaceBetween | Justify::SpaceAround => 0.0,
                };
            let cross_pos = cross_cursor
                + match params.align {
                    Align::Center => cross_free / 2.0,
                    Align::End => cross_free,
                    Align::Start => 0.0,
                };
            set_pos(doc, &kid.id, row, main_pos, cross_pos);
            main_cursor += cell + params.gap;
        }
        cross_cursor += depth[line_idx] + params.line_gap;
    }
}
