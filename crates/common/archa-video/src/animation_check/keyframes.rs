//! Keyframe checks: property keys, ordering, times, values and easing.

use crate::animation::Keyframe;
use crate::effects::catalogue;
use crate::spec::{ParamValue, VideoSpec};
use crate::timeline::{Clip, MAX_VOLUME};
use crate::validate::is_hex_color;

use super::property::{PropertySpec, resolve_property};
use super::{STRICT_ORDER_EPS, TIME_EPS, is_valid_easing};

pub(super) fn keyframe_issues(spec: &VideoSpec, clip: &Clip) -> Vec<String> {
    let mut issues = Vec::new();
    let max_per_prop = catalogue().keyframe_limits.per_property;
    let cid = &clip.id;
    for (prop, kfs) in &clip.keyframes {
        let Some(pspec) = resolve_property(spec, clip, prop) else {
            issues.push(format!(
                "clip \"{cid}\": property \"{prop}\" cannot be keyframed on this clip"
            ));
            continue;
        };
        if kfs.len() > max_per_prop {
            issues.push(format!(
                "clip \"{cid}\": property \"{prop}\" has {} keyframes, at most {max_per_prop} allowed",
                kfs.len()
            ));
        }
        let mut prev_t: Option<f64> = None;
        for kf in kfs {
            issues.extend(single_keyframe_issues(
                cid,
                prop,
                clip.duration,
                &pspec,
                kf,
                prev_t,
            ));
            prev_t = Some(kf.t);
        }
    }
    issues
}

fn single_keyframe_issues(
    cid: &str,
    prop: &str,
    duration: f64,
    pspec: &PropertySpec<'_>,
    kf: &Keyframe,
    prev_t: Option<f64>,
) -> Vec<String> {
    let mut issues = Vec::new();
    if !kf.t.is_finite() || kf.t < 0.0 || kf.t > duration + TIME_EPS {
        issues.push(format!(
            "clip \"{cid}\": keyframe on \"{prop}\" at t={} must be between 0 and {duration:.3}s",
            kf.t
        ));
    } else if let Some(prev) = prev_t
        && kf.t - prev <= STRICT_ORDER_EPS
    {
        issues.push(format!(
            "clip \"{cid}\": keyframes on \"{prop}\" must be strictly increasing (t={prev} then t={})",
            kf.t
        ));
    }
    if !is_valid_easing(&kf.easing) {
        issues.push(format!(
            "clip \"{cid}\": keyframe on \"{prop}\" has unknown easing \"{}\"",
            kf.easing
        ));
    }
    if let Some(msg) = value_issue(cid, prop, pspec, &kf.value) {
        issues.push(msg);
    }
    issues
}

fn value_issue(
    cid: &str,
    prop: &str,
    pspec: &PropertySpec<'_>,
    value: &ParamValue,
) -> Option<String> {
    match pspec {
        PropertySpec::Layout(name) => match value {
            ParamValue::Number(n) if n.is_finite() => {
                if *name == "opacity" && !(0.0..=1.0).contains(n) {
                    Some(format!(
                        "clip \"{cid}\": keyframe on \"opacity\" value {n} must be between 0 and 1"
                    ))
                } else if *name == "scale" && *n <= 0.0 {
                    Some(format!(
                        "clip \"{cid}\": keyframe on \"scale\" value {n} must be above 0"
                    ))
                } else {
                    None
                }
            }
            _ => Some(format!(
                "clip \"{cid}\": keyframe on \"{prop}\" must be a finite number"
            )),
        },
        PropertySpec::Volume => match value {
            ParamValue::Number(n) if n.is_finite() && (0.0..=MAX_VOLUME).contains(n) => None,
            _ => Some(format!(
                "clip \"{cid}\": keyframe on \"{prop}\" must be a number between 0 and {MAX_VOLUME}"
            )),
        },
        PropertySpec::Color => match value {
            ParamValue::Color(c) if is_hex_color(c) => None,
            _ => Some(format!(
                "clip \"{cid}\": keyframe on \"{prop}\" must be a #rrggbb color"
            )),
        },
        PropertySpec::ShotParam(param) => match (&param.value, value) {
            (ParamValue::Number(_), ParamValue::Number(n)) if n.is_finite() => {
                if param.min.is_some_and(|m| *n < m) || param.max.is_some_and(|m| *n > m) {
                    Some(format!(
                        "clip \"{cid}\": keyframe on \"{prop}\" value {n} is outside its min/max"
                    ))
                } else {
                    None
                }
            }
            (ParamValue::Color(_), ParamValue::Color(c)) if is_hex_color(c) => None,
            (ParamValue::Number(_), _) => Some(format!(
                "clip \"{cid}\": keyframe on \"{prop}\" must be a finite number"
            )),
            (ParamValue::Color(_), _) => Some(format!(
                "clip \"{cid}\": keyframe on \"{prop}\" must be a #rrggbb color"
            )),
        },
        PropertySpec::EffectParam { min, max } => match value {
            ParamValue::Number(n) if n.is_finite() && *n >= *min && *n <= *max => None,
            ParamValue::Number(n) => Some(format!(
                "clip \"{cid}\": keyframe on \"{prop}\" value {n} must be between {min} and {max}"
            )),
            ParamValue::Color(_) => Some(format!(
                "clip \"{cid}\": keyframe on \"{prop}\" must be a finite number"
            )),
        },
    }
}
