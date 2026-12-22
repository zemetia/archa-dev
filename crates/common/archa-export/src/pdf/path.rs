//! SVG path `d` parser emitting PDF path construction operators (`m`, `l`, `c`, `h`).
//! Supports `M/m`, `L/l`, `H/h`, `V/v`, `C/c`, `S/s`, `Q/q`, `T/t`, `A/a`, and `Z/z`.

use std::fmt::Write as _;

use archa_models::ViewBox;

/// Parses an SVG path data string `d` in `view_box` coordinates and writes PDF path operators
/// mapped into `(x_pt, y_bottom_pt, w_pt, h_pt)` (top-down Y flipped to PDF bottom-up Y).
#[allow(clippy::too_many_lines, clippy::many_single_char_names)]
pub fn write_svg_path_to_pdf(
    out: &mut String,
    d: &str,
    view_box: ViewBox,
    x_pt: f64,
    y_top_pt: f64,
    w_pt: f64,
    h_pt: f64,
) -> bool {
    let vb_w = if view_box.width.abs() > 1e-6 {
        view_box.width
    } else {
        1.0
    };
    let vb_h = if view_box.height.abs() > 1e-6 {
        view_box.height
    } else {
        1.0
    };
    let sx = w_pt / vb_w;
    let sy = h_pt / vb_h;

    let map_x = |vx: f64| x_pt + (vx - view_box.x) * sx;
    let map_y = |vy: f64| y_top_pt - (vy - view_box.y) * sy;

    let mut parser = PathParser::new(d);
    let mut cmd = '\0';
    let mut cx = 0.0_f64;
    let mut cy = 0.0_f64;
    let mut start_x = 0.0_f64;
    let mut start_y = 0.0_f64;
    let mut last_cp_x = 0.0_f64;
    let mut last_cp_y = 0.0_f64;
    let mut prev_cmd = '\0';
    let mut emitted = false;

    while let Some(next) = parser.next_cmd_or_number() {
        match next {
            Token::Cmd(c) => cmd = c,
            Token::Num(n) => {
                parser.unread_num(n);
                if cmd == '\0' {
                    break;
                }
            }
        }

        let rel = cmd.is_ascii_lowercase();
        match cmd.to_ascii_uppercase() {
            'M' => {
                let Some((x, y)) = parser.next_pair() else {
                    break;
                };
                let (nx, ny) = if rel { (cx + x, cy + y) } else { (x, y) };
                let _ = write!(out, "{:.3} {:.3} m ", map_x(nx), map_y(ny));
                cx = nx;
                cy = ny;
                start_x = nx;
                start_y = ny;
                prev_cmd = cmd;
                emitted = true;
                // Subsequent coordinate pairs after M/m are treated as implicit L/l.
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' => {
                let Some((x, y)) = parser.next_pair() else {
                    break;
                };
                let (nx, ny) = if rel { (cx + x, cy + y) } else { (x, y) };
                let _ = write!(out, "{:.3} {:.3} l ", map_x(nx), map_y(ny));
                cx = nx;
                cy = ny;
                prev_cmd = cmd;
                emitted = true;
            }
            'H' => {
                let Some(x) = parser.next_num() else {
                    break;
                };
                let nx = if rel { cx + x } else { x };
                let _ = write!(out, "{:.3} {:.3} l ", map_x(nx), map_y(cy));
                cx = nx;
                prev_cmd = cmd;
                emitted = true;
            }
            'V' => {
                let Some(y) = parser.next_num() else {
                    break;
                };
                let ny = if rel { cy + y } else { y };
                let _ = write!(out, "{:.3} {:.3} l ", map_x(cx), map_y(ny));
                cy = ny;
                prev_cmd = cmd;
                emitted = true;
            }
            'C' => {
                let (Some((x1, y1)), Some((x2, y2)), Some((x, y))) =
                    (parser.next_pair(), parser.next_pair(), parser.next_pair())
                else {
                    break;
                };
                let (ax1, ay1, ax2, ay2, ax, ay) = if rel {
                    (cx + x1, cy + y1, cx + x2, cy + y2, cx + x, cy + y)
                } else {
                    (x1, y1, x2, y2, x, y)
                };
                let _ = write!(
                    out,
                    "{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c ",
                    map_x(ax1),
                    map_y(ay1),
                    map_x(ax2),
                    map_y(ay2),
                    map_x(ax),
                    map_y(ay)
                );
                last_cp_x = ax2;
                last_cp_y = ay2;
                cx = ax;
                cy = ay;
                prev_cmd = cmd;
                emitted = true;
            }
            'S' => {
                let (Some((x2, y2)), Some((x, y))) = (parser.next_pair(), parser.next_pair())
                else {
                    break;
                };
                let (ax1, ay1) = if matches!(prev_cmd.to_ascii_uppercase(), 'C' | 'S') {
                    (2.0 * cx - last_cp_x, 2.0 * cy - last_cp_y)
                } else {
                    (cx, cy)
                };
                let (ax2, ay2, ax, ay) = if rel {
                    (cx + x2, cy + y2, cx + x, cy + y)
                } else {
                    (x2, y2, x, y)
                };
                let _ = write!(
                    out,
                    "{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c ",
                    map_x(ax1),
                    map_y(ay1),
                    map_x(ax2),
                    map_y(ay2),
                    map_x(ax),
                    map_y(ay)
                );
                last_cp_x = ax2;
                last_cp_y = ay2;
                cx = ax;
                cy = ay;
                prev_cmd = cmd;
                emitted = true;
            }
            'Q' => {
                let (Some((qx, qy)), Some((x, y))) = (parser.next_pair(), parser.next_pair())
                else {
                    break;
                };
                let (aqx, aqy, ax, ay) = if rel {
                    (cx + qx, cy + qy, cx + x, cy + y)
                } else {
                    (qx, qy, x, y)
                };
                let c1x = cx + (2.0 / 3.0) * (aqx - cx);
                let c1y = cy + (2.0 / 3.0) * (aqy - cy);
                let c2x = ax + (2.0 / 3.0) * (aqx - ax);
                let c2y = ay + (2.0 / 3.0) * (aqy - ay);
                let _ = write!(
                    out,
                    "{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c ",
                    map_x(c1x),
                    map_y(c1y),
                    map_x(c2x),
                    map_y(c2y),
                    map_x(ax),
                    map_y(ay)
                );
                last_cp_x = aqx;
                last_cp_y = aqy;
                cx = ax;
                cy = ay;
                prev_cmd = cmd;
                emitted = true;
            }
            'T' => {
                let Some((x, y)) = parser.next_pair() else {
                    break;
                };
                let (aqx, aqy) = if matches!(prev_cmd.to_ascii_uppercase(), 'Q' | 'T') {
                    (2.0 * cx - last_cp_x, 2.0 * cy - last_cp_y)
                } else {
                    (cx, cy)
                };
                let (ax, ay) = if rel { (cx + x, cy + y) } else { (x, y) };
                let c1x = cx + (2.0 / 3.0) * (aqx - cx);
                let c1y = cy + (2.0 / 3.0) * (aqy - cy);
                let c2x = ax + (2.0 / 3.0) * (aqx - ax);
                let c2y = ay + (2.0 / 3.0) * (aqy - ay);
                let _ = write!(
                    out,
                    "{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c ",
                    map_x(c1x),
                    map_y(c1y),
                    map_x(c2x),
                    map_y(c2y),
                    map_x(ax),
                    map_y(ay)
                );
                last_cp_x = aqx;
                last_cp_y = aqy;
                cx = ax;
                cy = ay;
                prev_cmd = cmd;
                emitted = true;
            }
            'A' => {
                let (Some(rx), Some(ry), Some(rot_deg), Some(large_arc), Some(sweep), Some((x, y))) = (
                    parser.next_num(),
                    parser.next_num(),
                    parser.next_num(),
                    parser.next_flag(),
                    parser.next_flag(),
                    parser.next_pair(),
                ) else {
                    break;
                };
                let (ax, ay) = if rel { (cx + x, cy + y) } else { (x, y) };
                let curves = arc_to_cubics(
                    cx,
                    cy,
                    rx.abs(),
                    ry.abs(),
                    rot_deg,
                    large_arc != 0,
                    sweep != 0,
                    ax,
                    ay,
                );
                for [x1, y1, x2, y2, ex, ey] in curves {
                    let _ = write!(
                        out,
                        "{:.3} {:.3} {:.3} {:.3} {:.3} {:.3} c ",
                        map_x(x1),
                        map_y(y1),
                        map_x(x2),
                        map_y(y2),
                        map_x(ex),
                        map_y(ey)
                    );
                }
                cx = ax;
                cy = ay;
                prev_cmd = cmd;
                emitted = true;
            }
            'Z' => {
                out.push_str("h ");
                cx = start_x;
                cy = start_y;
                prev_cmd = cmd;
                cmd = '\0';
            }
            _ => break,
        }
    }

    if emitted {
        out.push('\n');
    }
    emitted
}

/// Converts an SVG elliptical arc (endpoint parameterization) into cubic Bezier segments.
#[allow(clippy::too_many_arguments, clippy::many_single_char_names)]
fn arc_to_cubics(
    x1: f64,
    y1: f64,
    mut rx: f64,
    mut ry: f64,
    phi_deg: f64,
    large_arc: bool,
    sweep: bool,
    x2: f64,
    y2: f64,
) -> Vec<[f64; 6]> {
    if (x1 - x2).abs() < 1e-9 && (y1 - y2).abs() < 1e-9 {
        return Vec::new();
    }
    if rx < 1e-9 || ry < 1e-9 {
        return vec![[x1, y1, x2, y2, x2, y2]];
    }

    let phi = phi_deg.to_radians();
    let (sin_p, cos_p) = phi.sin_cos();

    let dx = (x1 - x2) * 0.5;
    let dy = (y1 - y2) * 0.5;
    let x1p = cos_p * dx + sin_p * dy;
    let y1p = -sin_p * dx + cos_p * dy;

    let mut rx2 = rx * rx;
    let mut ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let lambda = x1p2 / rx2 + y1p2 / ry2;
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
        rx2 = rx * rx;
        ry2 = ry * ry;
    }

    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = (rx2 * y1p2 + ry2 * x1p2).max(1e-12);
    let coef = if large_arc == sweep { -1.0 } else { 1.0 } * (num / den).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-ry * x1p / rx);

    let cx = cos_p * cxp - sin_p * cyp + f64::midpoint(x1, x2);
    let cy = sin_p * cxp + cos_p * cyp + f64::midpoint(y1, y2);

    let angle_between = |ux: f64, uy: f64, vx: f64, vy: f64| -> f64 {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy))
            .sqrt()
            .max(1e-12);
        let sign = if ux * vy - uy * vx < 0.0 { -1.0 } else { 1.0 };
        sign * (dot / len).clamp(-1.0, 1.0).acos()
    };

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = angle_between(1.0, 0.0, ux, uy);
    let mut dtheta = angle_between(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= std::f64::consts::TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += std::f64::consts::TAU;
    }

    let seg_count = (dtheta.abs() / (std::f64::consts::FRAC_PI_2))
        .ceil()
        .max(1.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = seg_count as usize;
    let dt = dtheta / seg_count;
    let alpha = (dt * 0.25).tan() * (4.0 / 3.0);

    let map = |px: f64, py: f64| -> (f64, f64) {
        (
            cx + cos_p * rx * px - sin_p * ry * py,
            cy + sin_p * rx * px + cos_p * ry * py,
        )
    };

    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let t1 = theta1 + (i as f64) * dt;
        let t2 = t1 + dt;
        let (s1, c1) = t1.sin_cos();
        let (s2, c2) = t2.sin_cos();
        let (x_1, y_1) = map(c1 - alpha * s1, s1 + alpha * c1);
        let (x_2, y_2) = map(c2 + alpha * s2, s2 - alpha * c2);
        let (x_e, y_e) = map(c2, s2);
        out.push([x_1, y_1, x_2, y_2, x_e, y_e]);
    }
    out
}

enum Token {
    Cmd(char),
    Num(f64),
}

struct PathParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    pending_num: Option<f64>,
}

impl<'a> PathParser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
            pending_num: None,
        }
    }

    fn skip_sep(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n' | b',')
        {
            self.pos += 1;
        }
    }

    fn unread_num(&mut self, n: f64) {
        self.pending_num = Some(n);
    }

    fn next_cmd_or_number(&mut self) -> Option<Token> {
        if let Some(n) = self.pending_num.take() {
            return Some(Token::Num(n));
        }
        self.skip_sep();
        if self.pos >= self.bytes.len() {
            return None;
        }
        let b = self.bytes[self.pos];
        if b.is_ascii_alphabetic() {
            self.pos += 1;
            Some(Token::Cmd(b as char))
        } else {
            self.next_num().map(Token::Num)
        }
    }

    fn next_flag(&mut self) -> Option<u8> {
        self.skip_sep();
        if self.pos >= self.bytes.len() {
            return None;
        }
        match self.bytes[self.pos] {
            b'0' => {
                self.pos += 1;
                Some(0)
            }
            b'1' => {
                self.pos += 1;
                Some(1)
            }
            _ => None,
        }
    }

    fn next_pair(&mut self) -> Option<(f64, f64)> {
        let x = self.next_num()?;
        let y = self.next_num()?;
        Some((x, y))
    }

    fn next_num(&mut self) -> Option<f64> {
        if let Some(n) = self.pending_num.take() {
            return Some(n);
        }
        self.skip_sep();
        if self.pos >= self.bytes.len() {
            return None;
        }
        let start = self.pos;
        if matches!(self.bytes[self.pos], b'+' | b'-') {
            self.pos += 1;
        }
        let mut seen_dot = false;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_digit() {
                self.pos += 1;
            } else if b == b'.' && !seen_dot {
                seen_dot = true;
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'e' | b'E') {
            let exp_start = self.pos;
            self.pos += 1;
            if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'+' | b'-') {
                self.pos += 1;
            }
            let digits_start = self.pos;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
            if self.pos == digits_start {
                self.pos = exp_start;
            }
        }
        if self.pos == start {
            return None;
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()?
            .parse::<f64>()
            .ok()
    }
}
