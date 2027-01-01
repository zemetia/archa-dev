//! Validation of keyframes, clip effects and transitions (ADR-0011, stage C2).
//! Every issue is a single actionable sentence naming the offending clip or transition id.

mod effects;
mod keyframes;
mod property;
mod transitions;

use std::collections::BTreeMap;

use crate::animation::EffectKind;
use crate::presets;
use crate::spec::VideoSpec;
use crate::timeline::Clip;

pub(crate) use property::resolve_property;

use effects::effect_issues;
use keyframes::keyframe_issues;
use transitions::transition_issues;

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

#[cfg(test)]
mod tests;
