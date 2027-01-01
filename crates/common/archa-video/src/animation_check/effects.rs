//! Effect checks: kinds, variants, easing and parameter ranges.

use std::collections::BTreeSet;

use crate::animation::ClipEffect;
use crate::effects::{catalogue, effect_info, effect_kind_name};
use crate::timeline::Clip;
use crate::validate::is_safe_id;

use super::{is_text_effect, is_valid_easing};

pub(super) fn effect_issues(clip: &Clip) -> Vec<String> {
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
