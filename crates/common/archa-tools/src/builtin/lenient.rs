//! Lenient input for node JSON.
//!
//! Agents write nodes the way CSS and the Electron `execute` API do (`"#5b5bd6"`, `padding: 16`, `sizing: "hug"`), but the
//! document model stores oklch `{ l, c, h, a }` colours and explicit padding / sizing objects. Each rejected guess costs
//! a model round trip, so the canvas tools convert the common forms before the node reaches the model:
//! - a string or `{ r, g, b }` under any `color` key, and a bare colour string inside `fills` / `strokes`;
//! - `padding` as a number, `[y, x]` or `[top, right, bottom, left]`;
//! - `sizing` as one mode for both axes.

#![allow(clippy::many_single_char_names)] // colour channels r/g/b/a and l/c/h are the domain names

use serde_json::{Map, Value, json};

/// Converts the shorthands in a node or patch to the stored form, in place. Unknown shapes are left alone so
/// the model's own validation still reports them.
pub fn normalize_node(value: &mut Value) {
    match value {
        Value::Object(map) => {
            expand_padding(map);
            expand_sizing(map);
            for key in ["fills", "strokes"] {
                if let Some(Value::Array(items)) = map.get_mut(key) {
                    for item in items.iter_mut() {
                        wrap_bare_colour(item, key == "strokes");
                    }
                }
            }
            for (key, child) in map.iter_mut() {
                if key == "color"
                    && let Some(c) = parse_colour(child)
                {
                    *child = c;
                } else {
                    normalize_node(child);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(normalize_node),
        _ => {}
    }
}

/// `padding: 16`, `[12, 20]` (vertical, horizontal) or `[t, r, b, l]` become `{ top, right, bottom, left }`.
fn expand_padding(map: &mut Map<String, Value>) {
    let Some(p) = map.get("padding") else { return };
    let nums: Vec<f64> = match p {
        Value::Number(n) => n.as_f64().into_iter().collect(),
        Value::Array(a) => a.iter().filter_map(Value::as_f64).collect(),
        _ => return,
    };
    let (top, right, bottom, left) = match nums[..] {
        [all] => (all, all, all, all),
        [y, x] => (y, x, y, x),
        [t, r, b, l] => (t, r, b, l),
        _ => return,
    };
    map.insert(
        "padding".to_owned(),
        json!({ "top": top, "right": right, "bottom": bottom, "left": left }),
    );
}

/// `sizing: "hug"` sets both axes.
fn expand_sizing(map: &mut Map<String, Value>) {
    if let Some(Value::String(mode)) = map.get("sizing") {
        let mode = mode.clone();
        map.insert(
            "sizing".to_owned(),
            json!({ "horizontal": mode, "vertical": mode }),
        );
    }
}

/// `"#fff"` in `fills` becomes `{ type: "solid", color }`, in `strokes` `{ color, width: 1 }`.
fn wrap_bare_colour(item: &mut Value, stroke: bool) {
    if let Some(color) = parse_colour(item) {
        *item = if stroke {
            json!({ "color": color, "width": 1 })
        } else {
            json!({ "type": "solid", "color": color })
        };
    }
}

fn parse_colour(value: &Value) -> Option<Value> {
    let (r, g, b, a) = match value {
        Value::String(s) => parse_hex(s)?,
        Value::Object(o) if !o.contains_key("l") => rgb_object(o)?,
        _ => return None,
    };
    let (l, c, h) = srgb_to_oklch(r, g, b);
    Some(json!({ "l": round(l, 4), "c": round(c, 4), "h": round(h, 2), "a": a }))
}

fn round(v: f64, places: i32) -> f64 {
    let f = 10_f64.powi(places);
    (v * f).round() / f
}

/// `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa` as 0..1 channels.
fn parse_hex(s: &str) -> Option<(f64, f64, f64, f64)> {
    let hex = s.trim().strip_prefix('#')?;
    if !hex.is_ascii() {
        return None;
    }
    let digits: Vec<u8> = match hex.len() {
        3 | 4 => hex
            .chars()
            .map(|c| {
                c.to_digit(16)
                    .map(|d| u8::try_from(d * 17).unwrap_or(u8::MAX))
            })
            .collect::<Option<_>>()?,
        6 | 8 => (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
            .collect::<Option<_>>()?,
        _ => return None,
    };
    let ch = |i: usize| f64::from(digits[i]) / 255.0;
    Some((ch(0), ch(1), ch(2), digits.get(3).map_or(1.0, |_| ch(3))))
}

/// `{ r, g, b, a? }` with channels 0..1, or 0..255 when any channel is above 1.
fn rgb_object(o: &Map<String, Value>) -> Option<(f64, f64, f64, f64)> {
    let get = |k: &str| o.get(k).and_then(Value::as_f64);
    let (r, g, b) = (get("r")?, get("g")?, get("b")?);
    let scale = if r.max(g).max(b) > 1.0 { 255.0 } else { 1.0 };
    Some((r / scale, g / scale, b / scale, get("a").unwrap_or(1.0)))
}

fn srgb_to_oklch(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let lin = |c: f64| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (lin(r), lin(g), lin(b));
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    let lab_l = 0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s;
    let lab_a = 1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s;
    let lab_b = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s;
    let chroma = lab_a.hypot(lab_b);
    let hue = if chroma < 1e-4 {
        0.0
    } else {
        lab_b.atan2(lab_a).to_degrees().rem_euclid(360.0)
    };
    (lab_l, chroma, hue)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lch(v: &Value) -> (f64, f64, f64) {
        (
            v["l"].as_f64().unwrap(),
            v["c"].as_f64().unwrap(),
            v["h"].as_f64().unwrap(),
        )
    }

    #[test]
    fn white_and_black_have_no_chroma() {
        let w = parse_colour(&json!("#ffffff")).unwrap();
        assert!((lch(&w).0 - 1.0).abs() < 1e-3 && lch(&w).1 < 1e-3);
        let k = parse_colour(&json!("#000")).unwrap();
        assert!(lch(&k).0 < 1e-3);
    }

    #[test]
    fn a_known_blue_lands_in_the_blue_hues() {
        let (l, c, h) = lch(&parse_colour(&json!("#0000ff")).unwrap());
        assert!((l - 0.452).abs() < 0.01 && (c - 0.313).abs() < 0.01 && (h - 264.05).abs() < 0.5);
    }

    #[test]
    fn short_hex_alpha_and_rgb_objects_work() {
        assert_eq!(
            parse_colour(&json!("#f00")),
            parse_colour(&json!("#ff0000"))
        );
        assert_eq!(
            parse_colour(&json!("#00000080")).unwrap()["a"],
            json!(128.0 / 255.0)
        );
        assert_eq!(
            parse_colour(&json!({ "r": 255, "g": 0, "b": 0 })),
            parse_colour(&json!("#ff0000"))
        );
        assert!(parse_colour(&json!("red")).is_none());
        assert!(parse_colour(&json!({ "l": 0.5, "c": 0.1, "h": 10 })).is_none());
    }

    #[test]
    fn normalises_fills_strokes_and_nested_colour_keys() {
        let mut node = json!({
            "type": "frame",
            "fills": ["#ffffff", { "type": "solid", "color": "#000" }],
            "strokes": ["#ccc"],
            "effects": [{ "color": "#00000040", "blur": 8 }],
        });
        normalize_node(&mut node);
        assert_eq!(node["fills"][0]["type"], "solid");
        assert!(node["fills"][0]["color"]["l"].is_number());
        assert!(node["fills"][1]["color"]["l"].is_number());
        assert_eq!(node["strokes"][0]["width"], 1);
        assert!(node["effects"][0]["color"]["l"].is_number());
    }

    #[test]
    fn expands_padding_and_sizing_shorthands() {
        let mut node =
            json!({ "padding": [12, 20], "sizing": "hug", "children": [{ "padding": 8 }] });
        normalize_node(&mut node);
        assert_eq!(
            node["padding"],
            json!({ "top": 12.0, "right": 20.0, "bottom": 12.0, "left": 20.0 })
        );
        assert_eq!(
            node["sizing"],
            json!({ "horizontal": "hug", "vertical": "hug" })
        );
        assert_eq!(node["children"][0]["padding"]["left"], json!(8.0));
        let mut full = json!({ "padding": { "top": 1, "right": 2, "bottom": 3, "left": 4 } });
        let before = full.clone();
        normalize_node(&mut full);
        assert_eq!(full, before);
    }

    #[test]
    fn stored_colours_are_left_untouched() {
        let original = json!({ "fills": [{ "type": "solid", "color": { "l": 0.5, "c": 0.1, "h": 20.0, "a": 1.0 } }] });
        let mut node = original.clone();
        normalize_node(&mut node);
        assert_eq!(node, original);
    }
}
