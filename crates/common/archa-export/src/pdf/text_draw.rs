//! Draws a text node into the PDF content stream: rich runs, curves and Canva-style effects.
//!
//! Text stays text (selectable, vector). A blur has no PDF form, so glows and soft shadows are a few stacked
//! outline passes whose alpha follows a gaussian falloff: no raster, no extra images, a few KB per effect.

use std::fmt::Write as _;

use archa_models::{Color, TextEffect, TextEffectKind, TextNode};

use crate::pdf::draw::PageBuilder;
use crate::pdf::rich::{self, PX_TO_PT, Piece};

/// How one pass paints the glyphs.
#[derive(Clone, Copy)]
enum Ink {
    /// Each piece in its own fills.
    Own,
    Solid(Color),
}

#[derive(Clone, Copy)]
enum Mode {
    Fill,
    /// Outline of this width in px.
    Stroke(f64),
}

#[derive(Clone, Copy)]
struct Pass {
    ink: Ink,
    mode: Mode,
    dx: f64,
    dy: f64,
}

const fn solid(color: Color) -> Pass {
    Pass {
        ink: Ink::Solid(color),
        mode: Mode::Fill,
        dx: 0.0,
        dy: 0.0,
    }
}

fn with_alpha(c: Color, k: f64) -> Color {
    Color {
        a: (c.a * k).clamp(0.0, 1.0),
        ..c
    }
}

/// A paler, less saturated colour: the hot core of a neon tube.
fn pale(c: Color, k: f64) -> Color {
    Color {
        l: (c.l + (1.0 - c.l) * k).min(1.0),
        c: c.c * (1.0 - k * 0.7),
        ..c
    }
}

const SOFT_STEPS: u32 = 12;

/// A gaussian blur of `sigma` px as stacked outlines of falling width, widest first.
fn soft(color: Color, sigma: f64, stem: f64, dx: f64, dy: f64) -> Vec<Pass> {
    if sigma <= 0.0 {
        return vec![Pass {
            dx,
            dy,
            ..solid(color)
        }];
    }
    let n = f64::from(SOFT_STEPS);
    // Blurring a thin stem spreads its ink: the peak is about stem / (sigma * sqrt(2 pi)), at most 0.9.
    let peak = (stem / (sigma * 2.507)).clamp(0.12, 0.9);
    let mut passes = Vec::new();
    let mut previous = 0.0;
    for k in 0..SOFT_STEPS {
        let kf = f64::from(k);
        let outer = 2.4 * sigma * (1.0 - kf / n);
        let inner = 2.4 * sigma * (1.0 - (kf + 1.0) / n);
        let d = f64::midpoint(outer, inner);
        let want = peak * (-(d / sigma).powi(2) / 2.0).exp() * color.a;
        let alpha = if previous >= 0.999 {
            0.0
        } else {
            1.0 - (1.0 - want) / (1.0 - previous)
        };
        previous = want.max(previous);
        passes.push(Pass {
            ink: Ink::Solid(Color {
                a: alpha.clamp(0.0, 1.0),
                ..color
            }),
            mode: Mode::Stroke(outer * 2.0),
            dx,
            dy,
        });
    }
    passes
}

#[allow(clippy::too_many_lines)]
/// The passes drawn under (or instead of) the words, and whether the words themselves still get painted.
fn effect_passes(t: &TextNode, fx: &TextEffect, ink: Color) -> (Vec<Pass>, bool) {
    let fs = t.font_size;
    // Typical stem width of the node's letters, px.
    let stem = fs * if t.font_weight >= 600 { 0.15 } else { 0.1 };
    let dist = fx.offset / 100.0 * fs * 0.25;
    let rad = fx.direction.to_radians();
    let (dx, dy) = (rad.cos() * dist, rad.sin() * dist);
    let opaque = (1.0 - fx.transparency / 100.0).clamp(0.0, 1.0);
    let width = (fx.thickness / 100.0 * fs * 0.16).max(0.5);
    match fx.kind {
        TextEffectKind::Drop => {
            let c = with_alpha(
                fx.color.unwrap_or(Color {
                    l: 0.0,
                    c: 0.0,
                    h: 0.0,
                    a: 1.0,
                }),
                opaque,
            );
            (soft(c, fx.blur / 100.0 * fs * 0.4, stem, dx, dy), true)
        }
        TextEffectKind::Glow => {
            let reach = fs * (0.06 + fx.spread / 100.0 * 0.3);
            let c = with_alpha(fx.color.unwrap_or(ink), opaque);
            let mut passes = soft(c, reach, stem, 0.0, 0.0);
            passes.extend(soft(c, reach, stem, 0.0, 0.0));
            (passes, true)
        }
        TextEffectKind::Echo => {
            let c = fx.color.unwrap_or(ink);
            (
                vec![
                    Pass {
                        dx: dx * 2.0,
                        dy: dy * 2.0,
                        ..solid(with_alpha(c, 0.25))
                    },
                    Pass {
                        dx,
                        dy,
                        ..solid(with_alpha(c, 0.5))
                    },
                ],
                true,
            )
        }
        TextEffectKind::Outline => (
            vec![Pass {
                ink: Ink::Solid(fx.color.unwrap_or(Color {
                    l: 0.0,
                    c: 0.0,
                    h: 0.0,
                    a: 1.0,
                })),
                mode: Mode::Stroke(width * 2.0),
                dx: 0.0,
                dy: 0.0,
            }],
            true,
        ),
        TextEffectKind::Splice => (
            vec![
                Pass {
                    dx,
                    dy,
                    ..solid(fx.color.unwrap_or_else(|| pale(ink, 0.6)))
                },
                Pass {
                    ink: Ink::Solid(ink),
                    mode: Mode::Stroke(width),
                    dx: 0.0,
                    dy: 0.0,
                },
            ],
            false,
        ),
        TextEffectKind::Hollow => (
            vec![Pass {
                ink: Ink::Solid(ink),
                mode: Mode::Stroke(width),
                dx: 0.0,
                dy: 0.0,
            }],
            false,
        ),
        TextEffectKind::Neon => {
            let glow = fx.color.unwrap_or(ink);
            let power = 0.4 + fx.intensity / 100.0 * 0.8;
            let mut passes = soft(with_alpha(glow, 0.9), fs * 0.35 * power, stem, 0.0, 0.0);
            passes.extend(soft(glow, fs * 0.12 * power, stem, 0.0, 0.0));
            passes.push(solid(pale(glow, 0.75)));
            (passes, false)
        }
        TextEffectKind::Glitch => (
            vec![
                Pass {
                    dx: -dx,
                    dy: -dy,
                    ..solid(Color {
                        l: 0.85,
                        c: 0.16,
                        h: 205.0,
                        a: 0.9,
                    })
                },
                Pass {
                    dx,
                    dy,
                    ..solid(with_alpha(
                        fx.color.unwrap_or(Color {
                            l: 0.66,
                            c: 0.27,
                            h: 340.0,
                            a: 1.0,
                        }),
                        0.9,
                    ))
                },
            ],
            true,
        ),
        TextEffectKind::Background => (Vec::new(), true),
    }
}

impl PageBuilder<'_, '_> {
    /// `(x, y)` is the node's top-left in px on the page; `w` and `h` its box.
    #[allow(clippy::many_single_char_names)]
    pub(super) fn draw_text_node(&mut self, t: &TextNode, x: f64, y: f64, w: f64, h: f64) {
        let laid = rich::layout(&*self.fonts, t, w, h);
        let ink = laid
            .pieces
            .iter()
            .find_map(|p| p.style.fills.first().copied())
            .or_else(|| {
                t.text_effect.is_some().then_some(Color {
                    l: 0.0,
                    c: 0.0,
                    h: 0.0,
                    a: 1.0,
                })
            });
        let Some(ink) = ink else {
            return;
        };
        let mut paint_own = true;
        if let Some(fx) = &t.text_effect {
            if fx.kind == TextEffectKind::Background && t.curve == 0.0 {
                self.draw_text_background(t, fx, &laid.lines, x, y);
            }
            let (passes, own) = effect_passes(t, fx, ink);
            for pass in &passes {
                self.draw_pass(&laid.pieces, *pass, x, y, t.curve != 0.0);
            }
            paint_own = own;
        }
        if paint_own {
            self.draw_pass(
                &laid.pieces,
                Pass {
                    ink: Ink::Own,
                    mode: Mode::Fill,
                    dx: 0.0,
                    dy: 0.0,
                },
                x,
                y,
                t.curve != 0.0,
            );
        }
        if t.curve == 0.0 {
            self.draw_decorations(&laid.pieces, x, y);
        }
    }

    fn draw_text_background(
        &mut self,
        t: &TextNode,
        fx: &TextEffect,
        lines: &[rich::LineBox],
        x: f64,
        y: f64,
    ) {
        let opaque = (1.0 - fx.transparency / 100.0).clamp(0.0, 1.0);
        let pad = fx.spread / 100.0 * t.font_size * 0.5;
        let colour = with_alpha(
            fx.color.unwrap_or(Color {
                l: 0.9,
                c: 0.16,
                h: 98.0,
                a: 1.0,
            }),
            opaque,
        );
        for line in lines.iter().filter(|l| l.width > 0.0) {
            let (bw, bh) = (line.width + pad * 2.0, line.height + pad * 0.6);
            let radius = bw.min(bh) * 0.5 * (fx.roundness / 100.0);
            self.out.push_str("q\n");
            self.color_op(colour, true);
            self.write_rounded_rect_path(
                x + line.x - pad,
                y + line.top - pad * 0.3,
                bw,
                bh,
                radius,
            );
            self.out.push_str("f\nQ\n");
        }
    }

    fn draw_pass(&mut self, pieces: &[Piece], pass: Pass, x: f64, y: f64, curved: bool) {
        for piece in pieces {
            if piece.text.trim().is_empty() {
                continue;
            }
            match (pass.ink, pass.mode) {
                (Ink::Own, _) => {
                    for c in piece.style.fills.clone() {
                        self.out.push_str("q\n");
                        self.color_op(c, true);
                        self.emit_piece(piece, x + pass.dx, y + pass.dy, 0, curved);
                        self.out.push_str("Q\n");
                    }
                }
                (Ink::Solid(c), Mode::Fill) => {
                    self.out.push_str("q\n");
                    self.color_op(c, true);
                    self.emit_piece(piece, x + pass.dx, y + pass.dy, 0, curved);
                    self.out.push_str("Q\n");
                }
                (Ink::Solid(c), Mode::Stroke(width)) => {
                    self.out.push_str("q\n");
                    self.color_op(c, false);
                    let _ = writeln!(self.out, "{:.3} w 1 j 1 J", width * PX_TO_PT);
                    self.emit_piece(piece, x + pass.dx, y + pass.dy, 1, curved);
                    self.out.push_str("Q\n");
                }
            }
        }
    }

    /// One piece as a text object; `render` is the PDF text rendering mode (0 fill, 1 stroke).
    #[allow(clippy::many_single_char_names)]
    fn emit_piece(&mut self, p: &Piece, ox: f64, oy: f64, render: u8, curved: bool) {
        let fs_pt = (p.style.size * PX_TO_PT).max(1.0);
        let ls_pt = if curved {
            0.0
        } else {
            p.style.spacing * PX_TO_PT
        };
        let runs = self.fonts.shape_line(
            &p.style.family,
            p.style.weight,
            p.style.slant,
            &p.text,
            fs_pt,
            ls_pt,
        );
        if runs.is_empty() {
            return;
        }
        let e = (ox + p.x) * PX_TO_PT;
        let f = self.page_h_pt - (oy + p.y) * PX_TO_PT;
        // Canvas rotation is clockwise with y down; PDF is y up.
        let (s, c) = (-p.angle).sin_cos();
        let _ = write!(self.out, "BT {render} Tr ");
        if ls_pt.abs() > 0.001 {
            let _ = write!(self.out, "{ls_pt:.3} Tc ");
        }
        if p.angle == 0.0 {
            let _ = write!(self.out, "{e:.2} {f:.2} Td ");
        } else {
            let _ = write!(self.out, "{c:.5} {s:.5} {:.5} {c:.5} {e:.3} {f:.3} Tm ", -s);
        }
        for run in &runs {
            let _ = write!(self.out, "/{} {fs_pt:.2} Tf ", run.resource_name);
            if run.is_embedded {
                let _ = write!(self.out, "<{}> Tj ", run.payload);
            } else {
                let _ = write!(
                    self.out,
                    "({}) Tj ",
                    crate::pdf::writer::pdf_escape(&run.payload)
                );
            }
        }
        self.out.push_str("0 Tr ET\n");
    }

    fn draw_decorations(&mut self, pieces: &[Piece], x: f64, y: f64) {
        for p in pieces
            .iter()
            .filter(|p| p.style.underline || p.style.strike)
        {
            let Some(c) = p.style.fills.first().copied() else {
                continue;
            };
            let stroke_w = (p.style.size * PX_TO_PT * 0.06).max(0.5);
            let x0 = (x + p.x) * PX_TO_PT;
            let x1 = x0 + p.width * PX_TO_PT;
            let base = self.page_h_pt - (y + p.y) * PX_TO_PT;
            self.out.push_str("q\n");
            self.color_op(c, false);
            if p.style.underline {
                let uy = base - p.style.size * PX_TO_PT * 0.12;
                let _ = writeln!(
                    self.out,
                    "{stroke_w:.2} w {x0:.3} {uy:.3} m {x1:.3} {uy:.3} l S"
                );
            }
            if p.style.strike {
                let sy = base + p.style.size * PX_TO_PT * 0.30;
                let _ = writeln!(
                    self.out,
                    "{stroke_w:.2} w {x0:.3} {sy:.3} m {x1:.3} {sy:.3} l S"
                );
            }
            self.out.push_str("Q\n");
        }
    }
}
