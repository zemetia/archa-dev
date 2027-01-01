//! Validation of keyframes, clip effects and transitions (ADR-0011, stage C2).
//! Every issue is a single actionable sentence naming the offending clip or transition id.

use std::collections::{BTreeMap, BTreeSet};

use crate::animation::{ClipEffect, EffectKind, Keyframe, Transition};
use crate::effects::{catalogue, effect_info, effect_kind_name};
use crate::presets;
use crate::spec::{ParamSpec, ParamValue, Shot, VideoSpec};
use crate::timeline::{Clip, ClipKind};
use crate::validate::{is_hex_color, is_safe_id};

pub(crate) const TIME_EPS: f64 = 1e-6;
pub(crate) const STRICT_ORDER_EPS: f64 = 1e-4;
pub(crate) const ADJACENT_EPS: f64 = 0.02;

/// Validates all keyframes, effects and transitions across `spec`.
#[must_use]
pub fn animation_issues(spec: &VideoSpec) -> Vec<String> {
    let mut issues = Vec::new();
    let mut clip_map: BTreeMap<&str, (&str, &Clip)> = BTreeMap::new();
    for track in &spec.tracks {
        for clip in &track.clips {
            clip_map.insert(clip.id.as_str(), (track.id.as_str(), clip));
            issues.extend(effect_issues(clip));
            issues.extend(keyframe_issues(spec, clip));
        }
    }
    issues.extend(transition_issues(&spec.transitions, &clip_map));
    issues
}

pub(crate) fn is_valid_easing(easing: &str) -> bool {
    presets::catalogue().easings.iter().any(|e| e == easing)
}

pub(crate) fn is_text_effect(kind: EffectKind) -> bool {
    matches!(kind, EffectKind::TextIn | EffectKind::TextOut)
}

fn effect_issues(clip: &Clip) -> Vec<String> {
    let mut issues = Vec::new();
    let cat = catalogue();
    let mut seen_ids = BTreeSet::new();
    for fx in &clip.effects {
        issues.extend(single_effect_issues(clip, fx, cat, &mut seen_ids));
    }
    issues
}

fn single_effect_issues<'a>(
    clip: &Clip,
    fx: &'a ClipEffect,
    cat: &crate::effects::Catalogue,
    seen_ids: &mut BTreeSet<&'a str>,
) -> Vec<String> {
    let cid = &clip.id;
    let fid = &fx.id;
    let mut issues = Vec::new();
    if !is_safe_id(fid) {
        issues.push(format!(
            "clip \"{cid}\": effect id \"{fid}\" must use letters, digits, - and _ only"
        ));
    } else if !seen_ids.insert(fid.as_str()) {
        issues.push(format!("clip \"{cid}\": duplicate effect id \"{fid}\""));
    }
    let info = effect_info(fx.kind);
    if !info.clip_kinds.contains(&clip.kind) {
        issues.push(format!(
            "clip \"{cid}\": effect \"{fid}\" ({}) is not allowed on {:?} clips",
            effect_kind_name(fx.kind),
            clip.kind
        ));
    }
    if is_text_effect(fx.kind) {
        if !fx.variant.is_empty() && !cat.text_variants.contains(&fx.variant) {
            issues.push(format!(
                "clip \"{cid}\": effect \"{fid}\" has unknown text variant \"{}\"",
                fx.variant
            ));
        }
    } else if !fx.variant.is_empty() {
        issues.push(format!(
            "clip \"{cid}\": effect \"{fid}\" ({}) must have an empty variant",
            effect_kind_name(fx.kind)
        ));
    }
    if !fx.easing.is_empty() && !is_valid_easing(&fx.easing) {
        issues.push(format!(
            "clip \"{cid}\": effect \"{fid}\" has unknown easing \"{}\"",
            fx.easing
        ));
    }
    for (k, v) in &fx.params {
        match info.params.iter().find(|p| &p.key == k) {
            None => issues.push(format!(
                "clip \"{cid}\": effect \"{fid}\" has unknown param \"{k}\""
            )),
            Some(param) if !v.is_finite() || *v < param.min || *v > param.max => {
                issues.push(format!(
                    "clip \"{cid}\": effect \"{fid}\" param \"{k}\" value {v} must be between {} and {}",
                    param.min, param.max
                ));
            }
            Some(_) => {}
        }
    }
    issues
}

/// Resolved kind of a property key on a clip.
pub(crate) enum PropertySpec<'a> {
    Layout(&'a str),
    Color,
    ShotParam(&'a ParamSpec),
    EffectParam { min: f64, max: f64 },
}

pub(crate) fn resolve_property<'a>(
    spec: &'a VideoSpec,
    clip: &'a Clip,
    prop: &'a str,
) -> Option<PropertySpec<'a>> {
    let cat = catalogue();
    if cat.layout_properties.iter().any(|p| p == prop) {
        return Some(PropertySpec::Layout(prop));
    }
    if cat.text_properties.iter().any(|p| p == prop) {
        return (clip.kind == ClipKind::Text).then_some(PropertySpec::Color);
    }
    if let Some(key) = prop.strip_prefix("param.") {
        if clip.kind != ClipKind::Scene {
            return None;
        }
        let shot: &Shot = clip
            .shot_id
            .as_deref()
            .and_then(|id| spec.shots.iter().find(|s| s.id == id))?;
        let param = shot.params.iter().find(|p| p.key == key)?;
        return Some(PropertySpec::ShotParam(param));
    }
    if let Some(rest) = prop.strip_prefix("fx.") {
        let (fx_id, param_key) = rest.split_once('.')?;
        let fx = clip.effects.iter().find(|e| e.id == fx_id)?;
        let param = effect_info(fx.kind)
            .params
            .iter()
            .find(|p| p.key == param_key)?;
        return Some(PropertySpec::EffectParam {
            min: param.min,
            max: param.max,
        });
    }
    None
}

fn keyframe_issues(spec: &VideoSpec, clip: &Clip) -> Vec<String> {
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

fn transition_issues(
    transitions: &[Transition],
    clip_map: &BTreeMap<&str, (&str, &Clip)>,
) -> Vec<String> {
    let mut issues = Vec::new();
    let dur_bounds = &catalogue().transition_duration;
    let mut seen_ids = BTreeSet::new();
    let mut seen_pairs = BTreeSet::new();
    let mut used_from = BTreeSet::new();
    let mut used_to = BTreeSet::new();

    for tr in transitions {
        let tid = &tr.id;
        if !is_safe_id(tid) {
            issues.push(format!(
                "transition \"{tid}\": id must use letters, digits, - and _ only"
            ));
        } else if !seen_ids.insert(tid.as_str()) {
            issues.push(format!("transition \"{tid}\": duplicate transition id"));
        }
        if !tr.easing.is_empty() && !is_valid_easing(&tr.easing) {
            issues.push(format!(
                "transition \"{tid}\": unknown easing \"{}\"",
                tr.easing
            ));
        }
        let from_entry = clip_map.get(tr.from.as_str());
        let to_entry = clip_map.get(tr.to.as_str());
        let (Some((from_track, from_clip)), Some((to_track, to_clip))) = (from_entry, to_entry)
        else {
            if from_entry.is_none() {
                issues.push(format!(
                    "transition \"{tid}\": unknown `from` clip \"{}\"",
                    tr.from
                ));
            }
            if to_entry.is_none() {
                issues.push(format!(
                    "transition \"{tid}\": unknown `to` clip \"{}\"",
                    tr.to
                ));
            }
            continue;
        };
        if from_track != to_track {
            issues.push(format!(
                "transition \"{tid}\": clips \"{}\" and \"{}\" must be on the same track",
                tr.from, tr.to
            ));
        }
        if (from_clip.end() - to_clip.start).abs() > ADJACENT_EPS {
            issues.push(format!(
                "transition \"{tid}\": clips \"{}\" and \"{}\" are not adjacent (gap {:.3}s)",
                tr.from,
                tr.to,
                (from_clip.end() - to_clip.start).abs()
            ));
        }
        let limit = from_clip.duration.min(to_clip.duration);
        if !tr.duration.is_finite()
            || tr.duration < dur_bounds.min - TIME_EPS
            || tr.duration > dur_bounds.max + TIME_EPS
            || tr.duration > limit + TIME_EPS
        {
            issues.push(format!(
                "transition \"{tid}\": duration {} must be between {} and {:.3}s",
                tr.duration,
                dur_bounds.min,
                dur_bounds.max.min(limit)
            ));
        }
        if seen_pairs.insert((tr.from.as_str(), tr.to.as_str())) {
            if !used_from.insert(tr.from.as_str()) {
                issues.push(format!(
                    "transition \"{tid}\": clip \"{}\" already has an outgoing transition",
                    tr.from
                ));
            }
            if !used_to.insert(tr.to.as_str()) {
                issues.push(format!(
                    "transition \"{tid}\": clip \"{}\" already has an incoming transition",
                    tr.to
                ));
            }
        } else {
            issues.push(format!(
                "transition \"{tid}\": duplicate transition between \"{}\" and \"{}\"",
                tr.from, tr.to
            ));
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::{EffectKind, TransitionKind};
    use crate::spec::{Aspect, CameraSpec, VideoStyle};
    use crate::timeline::{ClipLayout, TextStyle, Track};

    fn base_clip(id: &str, kind: ClipKind, start: f64, duration: f64) -> Clip {
        Clip {
            id: id.to_owned(),
            kind,
            name: id.to_owned(),
            start,
            duration,
            trim_in: 0.0,
            shot_id: (kind == ClipKind::Scene).then(|| "s1".to_owned()),
            source_duration: None,
            asset_path: (kind == ClipKind::Image).then(|| "images/a.png".to_owned()),
            text: (kind == ClipKind::Text).then(|| TextStyle {
                content: "Hi".to_owned(),
                size: 0.1,
                color: "#ffffff".to_owned(),
                weight: 400,
            }),
            layout: ClipLayout::default(),
            keyframes: BTreeMap::new(),
            effects: Vec::new(),
        }
    }

    fn base_spec(clips: Vec<Clip>) -> VideoSpec {
        VideoSpec {
            id: "v1".to_owned(),
            name: "Test".to_owned(),
            prompt: String::new(),
            aspect: Aspect {
                width: 16,
                height: 9,
            },
            resolution: 1080,
            fps: 30,
            style: VideoStyle::ThreeD,
            shots: vec![Shot {
                id: "s1".to_owned(),
                title: "S1".to_owned(),
                description: String::new(),
                duration: 5.0,
                camera: CameraSpec {
                    preset: "orbit".to_owned(),
                    speed: 1.0,
                    distance: 1.0,
                    easing: "linear".to_owned(),
                    extra: BTreeMap::new(),
                },
                params: vec![ParamSpec {
                    key: "speed".to_owned(),
                    label: "Speed".to_owned(),
                    value: ParamValue::Number(1.0),
                    min: Some(0.0),
                    max: Some(5.0),
                    step: Some(0.1),
                }],
                assets: Vec::new(),
            }],
            version: crate::spec::SPEC_VERSION,
            tracks: vec![Track {
                id: "t1".to_owned(),
                name: "Main".to_owned(),
                hidden: false,
                clips,
            }],
            transitions: Vec::new(),
            poster: None,
        }
    }

    #[test]
    fn valid_keyframes_effects_and_transitions_pass() {
        let mut a = base_clip("a", ClipKind::Scene, 0.0, 2.0);
        a.keyframes.insert(
            "opacity".to_owned(),
            vec![
                Keyframe {
                    t: 0.0,
                    value: ParamValue::Number(0.0),
                    easing: "linear".to_owned(),
                },
                Keyframe {
                    t: 1.0,
                    value: ParamValue::Number(1.0),
                    easing: "easeInOut".to_owned(),
                },
            ],
        );
        a.keyframes.insert(
            "param.speed".to_owned(),
            vec![Keyframe {
                t: 0.5,
                value: ParamValue::Number(2.0),
                easing: "cubic".to_owned(),
            }],
        );
        a.effects.push(ClipEffect {
            id: "fx-blur-1".to_owned(),
            kind: EffectKind::Blur,
            variant: String::new(),
            easing: String::new(),
            params: BTreeMap::from([("amount".to_owned(), 0.5)]),
        });
        a.keyframes.insert(
            "fx.fx-blur-1.amount".to_owned(),
            vec![Keyframe {
                t: 0.0,
                value: ParamValue::Number(0.0),
                easing: "linear".to_owned(),
            }],
        );
        let b = base_clip("b", ClipKind::Scene, 2.0, 2.0);
        let mut spec = base_spec(vec![a, b]);
        spec.transitions.push(Transition {
            id: "tr-1".to_owned(),
            from: "a".to_owned(),
            to: "b".to_owned(),
            kind: TransitionKind::Crossfade,
            duration: 0.8,
            easing: "easeInOut".to_owned(),
        });
        assert!(animation_issues(&spec).is_empty());
    }

    #[test]
    fn invalid_keyframe_and_effect_rules_are_reported() {
        let mut c = base_clip("img", ClipKind::Image, 0.0, 2.0);
        c.keyframes.insert(
            "color".to_owned(),
            vec![Keyframe {
                t: 0.0,
                value: ParamValue::Color("#ffffff".to_owned()),
                easing: "linear".to_owned(),
            }],
        );
        c.keyframes.insert(
            "opacity".to_owned(),
            vec![
                Keyframe {
                    t: 0.5,
                    value: ParamValue::Number(1.5),
                    easing: "bogus".to_owned(),
                },
                Keyframe {
                    t: 0.5,
                    value: ParamValue::Number(0.5),
                    easing: "linear".to_owned(),
                },
            ],
        );
        c.effects.push(ClipEffect {
            id: "fx1".to_owned(),
            kind: EffectKind::TextIn,
            variant: "nope".to_owned(),
            easing: "bad".to_owned(),
            params: BTreeMap::from([("extra".to_owned(), 1.0)]),
        });
        let issues = animation_issues(&base_spec(vec![c]));
        assert!(issues.iter().any(|i| i.contains("\"color\"")));
        assert!(issues.iter().any(|i| i.contains("between 0 and 1")));
        assert!(
            issues
                .iter()
                .any(|i| i.contains("unknown easing \"bogus\""))
        );
        assert!(issues.iter().any(|i| i.contains("strictly increasing")));
        assert!(issues.iter().any(|i| i.contains("not allowed on Image")));
        assert!(issues.iter().any(|i| i.contains("unknown text variant")));
        assert!(issues.iter().any(|i| i.contains("unknown param \"extra\"")));
    }

    #[test]
    fn transition_rules_enforce_track_adjacency_and_uniqueness() {
        let a = base_clip("a", ClipKind::Image, 0.0, 1.0);
        let b = base_clip("b", ClipKind::Image, 1.0, 1.0);
        let c = base_clip("c", ClipKind::Image, 2.5, 1.0);
        let mut spec = base_spec(vec![a, b, c]);
        spec.transitions = vec![
            Transition {
                id: "tr-1".to_owned(),
                from: "a".to_owned(),
                to: "b".to_owned(),
                kind: TransitionKind::Crossfade,
                duration: 2.0,
                easing: String::new(),
            },
            Transition {
                id: "tr-2".to_owned(),
                from: "a".to_owned(),
                to: "c".to_owned(),
                kind: TransitionKind::SlideLeft,
                duration: 0.5,
                easing: String::new(),
            },
        ];
        let issues = animation_issues(&spec);
        assert!(issues.iter().any(|i| i.contains("duration 2")));
        assert!(issues.iter().any(|i| i.contains("not adjacent")));
        assert!(issues.iter().any(|i| i.contains("outgoing transition")));
    }
}
