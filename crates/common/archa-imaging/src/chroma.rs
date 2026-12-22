//! Chroma key (ported faithfully from Electron 1.20.0 `packages/core/src/chromakey.ts`,
//! blueprint RENDERING/07): turns the flat colour behind a subject (a "greenscreen") into
//! transparency. Distance is measured on the chroma plane (Cb/Cr), so shaded or noisy backgrounds
//! of the same hue still key out; edges are soft, thin fringes are pulled in, and the key colour
//! that bled onto the subject is removed (despill).

use std::collections::{HashMap, HashSet};

use crate::RgbaImage;

/// Simple RGB Euclidean chroma key kept for backward compatibility.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChromaKey {
    pub key: [u8; 3],
    pub tolerance: f32,
    pub softness: f32,
}

impl ChromaKey {
    #[must_use]
    pub fn green() -> Self {
        Self {
            key: [0, 255, 0],
            tolerance: 0.25,
            softness: 0.1,
        }
    }

    pub fn apply(&self, image: &mut RgbaImage) {
        for px in image.pixels_mut().as_chunks_mut::<4>().0 {
            let d = self.distance(*px);
            let keep = if d <= self.tolerance {
                0.0
            } else if self.softness > 0.0 && d < self.tolerance + self.softness {
                (d - self.tolerance) / self.softness
            } else {
                1.0
            };
            px[3] = (f32::from(px[3]) * keep).round() as u8;
        }
    }

    fn distance(&self, px: [u8; 4]) -> f32 {
        let sq: f32 = (0..3)
            .map(|i| (f32::from(px[i]) - f32::from(self.key[i])).powi(2))
            .sum();
        sq.sqrt() / (255.0 * 3f32.sqrt())
    }
}

/// RGB colour triple for Cb/Cr chroma key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl Rgb {
    pub const GREEN: Self = Self {
        r: 0.0,
        g: 255.0,
        b: 0.0,
    };
    pub const MAGENTA: Self = Self {
        r: 255.0,
        g: 0.0,
        b: 255.0,
    };
    pub const BLUE: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 255.0,
    };

    #[must_use]
    pub fn to_hex(self) -> String {
        let red = self.r.round().clamp(0.0, 255.0) as u8;
        let green = self.g.round().clamp(0.0, 255.0) as u8;
        let blue = self.b.round().clamp(0.0, 255.0) as u8;
        format!("#{red:02x}{green:02x}{blue:02x}")
    }
}

/// Options matching Electron `KeyOptions` (`packages/core/src/chromakey.ts`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyOptions {
    /// `#rrggbb`, `green` | `magenta` | `blue` | `auto` (sample border). Default `auto`.
    pub color: Option<String>,
    /// 0–100: how far from the key colour still counts as background. Default 40.
    pub tolerance: Option<f32>,
    /// Pixels of edge softening / fringe removal, 0–8. Default 1.
    pub feather: Option<f32>,
    /// Remove the key colour from the subject's edges. Default `true`.
    pub despill: Option<bool>,
}

/// Diagnostics returned by [`chroma_key`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyStats {
    /// Share of all pixels that ended up fully or mostly transparent (alpha < 128).
    pub transparent: f32,
    /// Share of border pixels still visible (alpha > 16; should be ~0 for a clean key).
    pub border_opaque: f32,
    /// How much of the border was the key colour before keying (1.0 = flat backdrop).
    pub border_match: f32,
}

/// Outcome returned by [`chroma_key`].
#[derive(Clone, Debug, PartialEq)]
pub struct KeyResult {
    pub key: Rgb,
    pub hex: String,
    pub stats: KeyStats,
    pub issues: Vec<String>,
    pub ok: bool,
}

/// `#rgb` / `#rrggbb` / `green` | `magenta` | `blue` -> [`Rgb`]; `None` for `auto` or unreadable.
#[must_use]
pub fn parse_key_color(input: Option<&str>) -> Option<Rgb> {
    let lower = input?.trim().to_ascii_lowercase();
    match lower.as_str() {
        "green" => return Some(Rgb::GREEN),
        "magenta" => return Some(Rgb::MAGENTA),
        "blue" => return Some(Rgb::BLUE),
        _ => {}
    }
    let hex = lower.strip_prefix('#').unwrap_or(&lower);
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let full = if hex.len() == 3 {
        let mut expanded = String::with_capacity(6);
        for ch in hex.chars() {
            expanded.push(ch);
            expanded.push(ch);
        }
        expanded
    } else if hex.len() == 6 {
        hex.to_owned()
    } else {
        return None;
    };
    let red = u8::from_str_radix(&full[0..2], 16).ok()?;
    let green = u8::from_str_radix(&full[2..4], 16).ok()?;
    let blue = u8::from_str_radix(&full[4..6], 16).ok()?;
    Some(Rgb {
        r: f32::from(red),
        g: f32::from(green),
        b: f32::from(blue),
    })
}

fn cb(red: f32, green: f32, blue: f32) -> f32 {
    -0.168_736 * red - 0.331_264 * green + 0.5 * blue
}

fn cr(red: f32, green: f32, blue: f32) -> f32 {
    0.5 * red - 0.418_688 * green - 0.081_312 * blue
}

fn chroma_scale(key: Rgb) -> f32 {
    cb(key.r, key.g, key.b)
        .hypot(cr(key.r, key.g, key.b))
        .max(60.0)
}

/// Indexes (pixel numbers) of the outer ring, about 2% of the shorter side wide (at least 1 px).
fn ring_pixels(width: usize, height: usize) -> Vec<usize> {
    let thickness = (width.min(height) as f32 * 0.02).round().max(1.0) as usize;
    let mut out = Vec::new();
    for row in 0..height {
        let edge_row = row < thickness || row >= height - thickness;
        for col in 0..width {
            if edge_row || col < thickness || col >= width - thickness {
                out.push(row * width + col);
            }
        }
    }
    out
}

fn match_share(rgba: &[u8], pixels: &[usize], key: Rgb) -> f32 {
    if pixels.is_empty() {
        return 0.0;
    }
    let ref_blue = cb(key.r, key.g, key.b);
    let ref_red = cr(key.r, key.g, key.b);
    let limit = chroma_scale(key) * 0.5;
    let mut matches = 0usize;
    for &pix in pixels {
        let offset = pix * 4;
        let red = f32::from(rgba[offset]);
        let green = f32::from(rgba[offset + 1]);
        let blue = f32::from(rgba[offset + 2]);
        if (cb(red, green, blue) - ref_blue).hypot(cr(red, green, blue) - ref_red) <= limit {
            matches += 1;
        }
    }
    matches as f32 / pixels.len() as f32
}

/// Detects the most common opaque colour along the image's outer ring border.
#[must_use]
pub fn detect_key(image: &RgbaImage) -> (Rgb, f32) {
    let width = image.width() as usize;
    let height = image.height() as usize;
    if width == 0 || height == 0 {
        return (Rgb::GREEN, 0.0);
    }
    let rgba = image.pixels();
    let ring = ring_pixels(width, height);
    let mut buckets: HashMap<u16, (usize, f32, f32, f32)> = HashMap::new();
    for &pix in &ring {
        let offset = pix * 4;
        if rgba[offset + 3] < 128 {
            continue;
        }
        let red = rgba[offset];
        let green = rgba[offset + 1];
        let blue = rgba[offset + 2];
        let bucket =
            (u16::from(red >> 5) << 6) | (u16::from(green >> 5) << 3) | u16::from(blue >> 5);
        let entry = buckets.entry(bucket).or_insert((0, 0.0, 0.0, 0.0));
        entry.0 += 1;
        entry.1 += f32::from(red);
        entry.2 += f32::from(green);
        entry.3 += f32::from(blue);
    }
    let Some((_, best)) = buckets
        .into_iter()
        .max_by_key(|(bucket, entry)| (entry.0, std::cmp::Reverse(*bucket)))
    else {
        return (Rgb::GREEN, 0.0);
    };
    let count = best.0 as f32;
    let key = Rgb {
        r: best.1 / count,
        g: best.2 / count,
        b: best.3 / count,
    };
    let match_ratio = match_share(rgba, &ring, key);
    (key, match_ratio)
}

/// O(1)-per-pixel sliding-window box blur of one alpha plane (radius capped to 8, edges clamped).
fn blur_alpha(alpha: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    let mut tmp = vec![0.0f32; width * height];
    let mut out = vec![0.0f32; width * height];
    let rad = radius.min(8);
    if rad == 0 || width == 0 || height == 0 {
        return alpha.to_vec();
    }
    let denom = (2 * rad + 1) as f32;
    for row in 0..height {
        let row_start = row * width;
        let mut sum = 0.0f32;
        for step in 0..=(2 * rad) {
            let sample_x = step.saturating_sub(rad).min(width - 1);
            sum += alpha[row_start + sample_x];
        }
        for col in 0..width {
            tmp[row_start + col] = sum / denom;
            let old_x = col.saturating_sub(rad);
            let new_x = (col + rad + 1).min(width - 1);
            sum += alpha[row_start + new_x] - alpha[row_start + old_x];
        }
    }
    for col in 0..width {
        let mut sum = 0.0f32;
        for step in 0..=(2 * rad) {
            let sample_y = step.saturating_sub(rad).min(height - 1);
            sum += tmp[sample_y * width + col];
        }
        for row in 0..height {
            out[row * width + col] = sum / denom;
            let old_y = row.saturating_sub(rad);
            let new_y = (row + rad + 1).min(height - 1);
            sum += tmp[new_y * width + col] - tmp[old_y * width + col];
        }
    }
    out
}

fn compute_alpha(rgba: &[u8], key: Rgb, tolerance: f32) -> Vec<f32> {
    let thresh_high = chroma_scale(key) * (tolerance / 100.0) * 1.2;
    let thresh_low = thresh_high * 0.6;
    let ref_blue = cb(key.r, key.g, key.b);
    let ref_red = cr(key.r, key.g, key.b);

    rgba.as_chunks::<4>()
        .0
        .iter()
        .map(|px| {
            let red = f32::from(px[0]);
            let green = f32::from(px[1]);
            let blue = f32::from(px[2]);
            let dist = (cb(red, green, blue) - ref_blue).hypot(cr(red, green, blue) - ref_red);
            let keep = if dist <= thresh_low {
                0.0
            } else if dist >= thresh_high {
                1.0
            } else {
                (dist - thresh_low) / (thresh_high - thresh_low)
            };
            keep * (f32::from(px[3]) / 255.0) * 255.0
        })
        .collect()
}

fn apply_despill(px: &mut [u8; 4], dir_blue: f32, dir_red: f32, key_len: f32) {
    let red = f32::from(px[0]);
    let green = f32::from(px[1]);
    let blue = f32::from(px[2]);
    let luma = 0.299 * red + 0.587 * green + 0.114 * blue;
    let mut chroma_blue = cb(red, green, blue);
    let mut chroma_red = cr(red, green, blue);
    let spill = (chroma_blue * dir_blue + chroma_red * dir_red).max(0.0);
    let cut = (spill - key_len * 0.1).max(0.0);
    chroma_blue -= cut * dir_blue;
    chroma_red -= cut * dir_red;
    px[0] = (luma + 1.402 * chroma_red).round().clamp(0.0, 255.0) as u8;
    px[1] = (luma - 0.344_136 * chroma_blue - 0.714_136 * chroma_red)
        .round()
        .clamp(0.0, 255.0) as u8;
    px[2] = (luma + 1.772 * chroma_blue).round().clamp(0.0, 255.0) as u8;
}

fn resolve_key(image: &RgbaImage, ring: &[usize], requested: Option<Rgb>) -> (Rgb, f32) {
    let (det_key, det_match) = detect_key(image);
    if let Some(req) = requested {
        let near = (cb(det_key.r, det_key.g, det_key.b) - cb(req.r, req.g, req.b))
            .hypot(cr(det_key.r, det_key.g, det_key.b) - cr(req.r, req.g, req.b))
            <= chroma_scale(req) * 0.6;
        let chosen = if near && det_match > 0.5 {
            det_key
        } else {
            req
        };
        let share = match_share(image.pixels(), ring, chosen);
        (chosen, share)
    } else {
        (det_key, det_match)
    }
}

fn collect_key_issues(hex: &str, stats: KeyStats) -> Vec<String> {
    let mut issues = Vec::new();
    if stats.transparent < 0.02 {
        issues.push(format!(
            "Almost nothing matched {hex}. The key colour may be wrong; try another or use Remove background."
        ));
    } else if stats.transparent > 0.97 {
        issues.push(format!(
            "Nearly everything was keyed out ({}%). The subject may share the key colour; lower the tolerance or regenerate on another colour.",
            (stats.transparent * 100.0).round() as u32
        ));
    }
    if stats.border_opaque > 0.05 {
        issues.push(format!(
            "{}% of the edge is still visible: the backdrop is uneven. Raise the tolerance or use Remove background.",
            (stats.border_opaque * 100.0).round() as u32
        ));
    }
    issues
}

/// Keys the picture in place using Cb/Cr chroma distance, feathering, and despill.
/// `ok` is `false` (and pixels are left untouched) when the key colour is not present on the border.
pub fn chroma_key(image: &mut RgbaImage, opts: &KeyOptions) -> KeyResult {
    let width = image.width() as usize;
    let height = image.height() as usize;
    let requested = parse_key_color(opts.color.as_deref());
    let ring = ring_pixels(width, height);
    let (key, border_match) = resolve_key(image, &ring, requested);
    let hex = key.to_hex();

    if border_match < 0.5 {
        let label = if requested.is_some() { &hex } else { "colour" };
        let issue = format!(
            "The picture's edge is not a flat {label} ({}% matches). Regenerate on a plain backdrop or use Remove background (on-device model).",
            (border_match * 100.0).round() as u32
        );
        return KeyResult {
            key,
            hex,
            stats: KeyStats {
                transparent: 0.0,
                border_opaque: 1.0,
                border_match,
            },
            issues: vec![issue],
            ok: false,
        };
    }

    let tolerance = opts.tolerance.unwrap_or(40.0).clamp(1.0, 100.0);
    let alpha = compute_alpha(image.pixels(), key, tolerance);
    let feather = opts.feather.unwrap_or(1.0).round().clamp(0.0, 8.0) as usize;
    let matte = (feather > 0).then(|| blur_alpha(&alpha, width, height, feather));
    let near = opts
        .despill
        .unwrap_or(true)
        .then(|| blur_alpha(&alpha, width, height, 3));

    let ref_blue = cb(key.r, key.g, key.b);
    let ref_red = cr(key.r, key.g, key.b);
    let key_len = ref_blue.hypot(ref_red).max(1.0);
    let dir_blue = ref_blue / key_len;
    let dir_red = ref_red / key_len;

    let border: HashSet<usize> = ring.iter().copied().collect();
    let mut clear_count = 0usize;
    let mut border_opaque_count = 0usize;
    let total = alpha.len();

    for (idx, px) in image
        .pixels_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let out_alpha = matte
            .as_ref()
            .map_or(alpha[idx], |blurred| alpha[idx].min(blurred[idx]));
        if let Some(ref near_map) = near
            && out_alpha > 0.0
            && near_map[idx] < 252.0
        {
            apply_despill(px, dir_blue, dir_red, key_len);
        }
        px[3] = out_alpha.round().clamp(0.0, 255.0) as u8;
        if out_alpha < 128.0 {
            clear_count += 1;
        }
        if out_alpha > 16.0 && border.contains(&idx) {
            border_opaque_count += 1;
        }
    }

    let stats = KeyStats {
        transparent: if total > 0 {
            clear_count as f32 / total as f32
        } else {
            0.0
        },
        border_opaque: if ring.is_empty() {
            0.0
        } else {
            border_opaque_count as f32 / ring.len() as f32
        },
        border_match,
    };
    let issues = collect_key_issues(&hex, stats);
    let ok = issues.is_empty();
    KeyResult {
        key,
        hex,
        stats,
        issues,
        ok,
    }
}
