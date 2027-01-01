//! Keyframe interpolation and re-timing helpers matching `engine/animation/interpolate.ts`,
//! `engine/clips/split.ts`, and `engine/clips/trim.ts`.

use std::collections::{BTreeMap, BTreeSet};

use crate::animate::MATCH_EPS;
use crate::animation::Keyframe;
use crate::spec::ParamValue;

use super::EPS;

fn ease(id: &str, raw_x: f64) -> f64 {
    let x = raw_x.clamp(0.0, 1.0);
    match id {
        "linear" => x,
        "easeIn" => x * x,
        "easeOut" => 1.0 - (1.0 - x) * (1.0 - x),
        "cubic" => {
            if x < 0.5 {
                4.0 * x * x * x
            } else {
                1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
            }
        }
        "expo" => {
            if x <= 0.0 {
                0.0
            } else if x >= 1.0 {
                1.0
            } else if x < 0.5 {
                2.0_f64.powf(20.0 * x - 10.0) / 2.0
            } else {
                (2.0 - 2.0_f64.powf(-20.0 * x + 10.0)) / 2.0
            }
        }
        // "easeInOut" and unknown ids fall back to easeInOut (matching easing.ts).
        _ => {
            if x < 0.5 {
                2.0 * x * x
            } else {
                1.0 - (-2.0 * x + 2.0).powi(2) / 2.0
            }
        }
    }
}

fn parse_hex_color(value: &str) -> Option<(f64, f64, f64)> {
    let hex = value.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some((f64::from(r), f64::from(g), f64::from(b)))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn to_hex_byte(n: f64) -> u8 {
    n.round().clamp(0.0, 255.0) as u8
}

fn lerp_color(from: (f64, f64, f64), to: (f64, f64, f64), progress: f64) -> String {
    let red = to_hex_byte((to.0 - from.0).mul_add(progress, from.0));
    let green = to_hex_byte((to.1 - from.1).mul_add(progress, from.1));
    let blue = to_hex_byte((to.2 - from.2).mul_add(progress, from.2));
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// Evaluates sorted keyframes at clip-relative time `tc`.
pub(crate) fn value_at(kfs: &[Keyframe], tc: f64, fallback: &ParamValue) -> ParamValue {
    let Some(first) = kfs.first() else {
        return fallback.clone();
    };
    if tc <= first.t {
        return first.value.clone();
    }
    let Some(last) = kfs.last() else {
        return fallback.clone();
    };
    if tc >= last.t {
        return last.value.clone();
    }
    for pair in kfs.windows(2) {
        let left = &pair[0];
        let right = &pair[1];
        if tc < left.t || tc > right.t {
            continue;
        }
        let span = right.t - left.t;
        if span <= 0.0 {
            return left.value.clone();
        }
        let p = ease(&left.easing, (tc - left.t) / span);
        return match (&left.value, &right.value) {
            (ParamValue::Number(a), ParamValue::Number(b)) => {
                ParamValue::Number((b - a).mul_add(p, *a))
            }
            (ParamValue::Color(a), ParamValue::Color(b)) => {
                if let (Some(ca), Some(cb)) = (parse_hex_color(a), parse_hex_color(b)) {
                    ParamValue::Color(lerp_color(ca, cb, p))
                } else {
                    left.value.clone()
                }
            }
            _ => left.value.clone(),
        };
    }
    last.value.clone()
}

pub(crate) fn easing_at(kfs: &[Keyframe], t: f64) -> String {
    let mut active = kfs
        .first()
        .map_or_else(|| "linear".to_owned(), |k| k.easing.clone());
    for kf in kfs {
        if kf.t <= t {
            active.clone_from(&kf.easing);
        } else {
            break;
        }
    }
    active
}

fn is_prop_allowed(prop: &str, allowed_fx: &BTreeSet<&str>) -> bool {
    let Some(rest) = prop.strip_prefix("fx.") else {
        return true;
    };
    rest.split_once('.')
        .is_some_and(|(fx_id, _)| allowed_fx.contains(fx_id))
}

pub(crate) fn split_keyframes(
    keyframes: &BTreeMap<String, Vec<Keyframe>>,
    cut_offset: f64,
    left_fx: &BTreeSet<&str>,
    right_fx: &BTreeSet<&str>,
) -> (
    BTreeMap<String, Vec<Keyframe>>,
    BTreeMap<String, Vec<Keyframe>>,
) {
    let mut left_out = BTreeMap::new();
    let mut right_out = BTreeMap::new();

    for (prop, list) in keyframes {
        let Some(first) = list.first() else {
            continue;
        };
        let cut_val = value_at(list, cut_offset, &first.value);
        let cut_easing = easing_at(list, cut_offset);

        if is_prop_allowed(prop, left_fx) {
            let mut left_list: Vec<Keyframe> = list
                .iter()
                .filter(|k| k.t <= cut_offset + MATCH_EPS)
                .cloned()
                .collect();
            if !left_list
                .iter()
                .any(|k| (k.t - cut_offset).abs() <= MATCH_EPS)
            {
                left_list.push(Keyframe {
                    t: cut_offset,
                    value: cut_val.clone(),
                    easing: cut_easing.clone(),
                });
            }
            left_list.sort_by(|a, b| a.t.total_cmp(&b.t));
            if !left_list.is_empty() {
                left_out.insert(prop.clone(), left_list);
            }
        }

        if is_prop_allowed(prop, right_fx) {
            let mut right_list: Vec<Keyframe> = list
                .iter()
                .filter(|k| k.t >= cut_offset - MATCH_EPS)
                .map(|k| Keyframe {
                    t: (k.t - cut_offset).max(0.0),
                    value: k.value.clone(),
                    easing: k.easing.clone(),
                })
                .collect();
            if !right_list.iter().any(|k| k.t.abs() <= MATCH_EPS) {
                right_list.insert(
                    0,
                    Keyframe {
                        t: 0.0,
                        value: cut_val,
                        easing: cut_easing,
                    },
                );
            }
            right_list.sort_by(|a, b| a.t.total_cmp(&b.t));
            if !right_list.is_empty() {
                right_out.insert(prop.clone(), right_list);
            }
        }
    }

    (left_out, right_out)
}

pub(crate) fn shift_keyframes_for_start_trim(
    keyframes: &BTreeMap<String, Vec<Keyframe>>,
    delta: f64,
    next_duration: f64,
) -> BTreeMap<String, Vec<Keyframe>> {
    if keyframes.is_empty() || delta.abs() < EPS {
        return keyframes.clone();
    }
    let mut out = BTreeMap::new();
    for (prop, list) in keyframes {
        let Some(first) = list.first() else {
            continue;
        };
        let has_before_zero = delta > 0.0 && list.iter().any(|k| k.t < delta - MATCH_EPS);
        let mut shifted: Vec<Keyframe> = list
            .iter()
            .map(|k| Keyframe {
                t: k.t - delta,
                value: k.value.clone(),
                easing: k.easing.clone(),
            })
            .filter(|k| k.t >= -MATCH_EPS && k.t <= next_duration + MATCH_EPS)
            .map(|mut k| {
                k.t = k.t.clamp(0.0, next_duration);
                k
            })
            .collect();

        if has_before_zero && !shifted.iter().any(|k| k.t.abs() <= MATCH_EPS) {
            shifted.insert(
                0,
                Keyframe {
                    t: 0.0,
                    value: value_at(list, delta, &first.value),
                    easing: easing_at(list, delta),
                },
            );
        }
        shifted.sort_by(|a, b| a.t.total_cmp(&b.t));
        if !shifted.is_empty() {
            out.insert(prop.clone(), shifted);
        }
    }
    out
}

pub(crate) fn clamp_keyframes_for_end_trim(
    keyframes: &BTreeMap<String, Vec<Keyframe>>,
    next_duration: f64,
) -> BTreeMap<String, Vec<Keyframe>> {
    let mut out = BTreeMap::new();
    for (prop, list) in keyframes {
        let Some(first) = list.first() else {
            continue;
        };
        let has_after_end = list.iter().any(|k| k.t > next_duration + MATCH_EPS);
        let mut kept: Vec<Keyframe> = list
            .iter()
            .filter(|k| k.t <= next_duration + MATCH_EPS)
            .map(|k| Keyframe {
                t: k.t.min(next_duration),
                value: k.value.clone(),
                easing: k.easing.clone(),
            })
            .collect();

        if has_after_end
            && !kept
                .iter()
                .any(|k| (k.t - next_duration).abs() <= MATCH_EPS)
        {
            kept.push(Keyframe {
                t: next_duration,
                value: value_at(list, next_duration, &first.value),
                easing: easing_at(list, next_duration),
            });
        }
        kept.sort_by(|a, b| a.t.total_cmp(&b.t));
        if !kept.is_empty() {
            out.insert(prop.clone(), kept);
        }
    }
    out
}
