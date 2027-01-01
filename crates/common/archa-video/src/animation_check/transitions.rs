//! Transition checks: adjacency, duration, easing and uniqueness.

use std::collections::{BTreeMap, BTreeSet};

use crate::animation::Transition;
use crate::effects::catalogue;
use crate::timeline::Clip;
use crate::validate::is_safe_id;

use super::{ADJACENT_EPS, TIME_EPS, is_valid_easing};

pub(super) fn transition_issues(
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
