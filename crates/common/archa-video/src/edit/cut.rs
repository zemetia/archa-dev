//! Splitting and trimming clips while keeping keyframes, effects and transitions consistent.

use std::collections::BTreeSet;

use crate::animation::{ClipEffect, EffectKind};
use crate::error::{Result, VideoError};
use crate::spec::VideoSpec;
use crate::upgrade::MIN_CLIP_SECONDS;

use super::keyframes::{
    clamp_keyframes_for_end_trim, shift_keyframes_for_start_trim, split_keyframes,
};
use super::{EPS, Edge, find_clip_pos, is_source_bound, source_length, try_edit, unique_clip_id};

/// Splits `clip_id` at timeline time `at` (strictly more than `MIN_CLIP_SECONDS` from both edges).
/// Returns `(left_id = original clip_id, right_id = new id)`.
pub fn split_clip(spec: &mut VideoSpec, clip_id: &str, at: f64) -> Result<(String, String)> {
    try_edit(spec, |s| {
        let (ti, ci) = find_clip_pos(s, clip_id)?;
        let clip = s.tracks[ti].clips[ci].clone();
        let end = clip.end();
        let min_at = clip.start + MIN_CLIP_SECONDS;
        let max_at = end - MIN_CLIP_SECONDS;

        if !at.is_finite() || at <= min_at + EPS || at >= max_at - EPS {
            return Err(VideoError::Invalid(format!(
                "clip \"{clip_id}\": split point {at:.2}s must be strictly between {min_at:.2}s and {max_at:.2}s (at least {MIN_CLIP_SECONDS}s from both edges)"
            )));
        }

        let cut_offset = at - clip.start;
        let right_id = unique_clip_id(s, &clip.id);

        let left_effects: Vec<ClipEffect> = clip
            .effects
            .iter()
            .filter(|e| e.kind != EffectKind::FadeOut)
            .cloned()
            .collect();
        let right_effects: Vec<ClipEffect> = clip
            .effects
            .iter()
            .filter(|e| e.kind != EffectKind::FadeIn)
            .cloned()
            .collect();

        let left_fx_ids: BTreeSet<&str> = left_effects.iter().map(|e| e.id.as_str()).collect();
        let right_fx_ids: BTreeSet<&str> = right_effects.iter().map(|e| e.id.as_str()).collect();
        let (left_kfs, right_kfs) =
            split_keyframes(&clip.keyframes, cut_offset, &left_fx_ids, &right_fx_ids);

        let mut left = clip.clone();
        left.duration = cut_offset;
        left.effects = left_effects;
        left.keyframes = left_kfs;

        let mut right = clip.clone();
        right.id.clone_from(&right_id);
        right.start = at;
        right.duration = end - at;
        right.trim_in = if is_source_bound(clip.kind) {
            clip.trim_in + cut_offset
        } else {
            0.0
        };
        right.effects = right_effects;
        right.keyframes = right_kfs;

        let left_id = left.id.clone();
        s.tracks[ti].clips[ci] = left;
        s.tracks[ti].clips.insert(ci + 1, right);

        // Outgoing transition (`from == clip_id`) moves to the right half;
        // incoming transition (`to == clip_id`) stays on the left half.
        for tr in &mut s.transitions {
            if tr.from == clip_id {
                tr.from.clone_from(&right_id);
            } else if tr.to == clip_id {
                tr.to.clone_from(&left_id);
            }
        }

        Ok((left_id, right_id))
    })
}

/// Trims a clip's `Start` or `End` edge to exact timeline time `to`.
/// Rejects values outside source, neighbour or `MIN_CLIP_SECONDS` limits instead of clamping.
pub fn trim_clip(spec: &mut VideoSpec, clip_id: &str, edge: Edge, to: f64) -> Result<()> {
    try_edit(spec, |s| {
        if !to.is_finite() {
            return Err(VideoError::Invalid(format!(
                "clip \"{clip_id}\": trim time must be finite (got {to})"
            )));
        }
        let (ti, ci) = find_clip_pos(s, clip_id)?;
        match edge {
            Edge::Start => trim_start(s, ti, ci, to),
            Edge::End => trim_end(s, ti, ci, to),
        }
    })
}

fn trim_start(s: &mut VideoSpec, ti: usize, ci: usize, to: f64) -> Result<()> {
    let clip = s.tracks[ti].clips[ci].clone();
    let clip_id = clip.id.as_str();
    let src_len = source_length(s, &clip);
    let end = clip.end();

    let mut prev_end = 0.0_f64;
    let mut prev_id: Option<&str> = None;
    for other in &s.tracks[ti].clips {
        if other.id == clip.id {
            continue;
        }
        let other_end = other.end();
        if other.start < clip.start && other_end > prev_end {
            prev_end = other_end;
            prev_id = Some(other.id.as_str());
        }
    }
    let mut min_start = prev_end.max(0.0);
    let mut min_reason = prev_id.map_or_else(
        || "start of timeline".to_owned(),
        |id| format!("end of clip \"{id}\""),
    );
    if src_len.is_some() {
        let src_min = clip.start - clip.trim_in;
        if src_min > min_start {
            min_start = src_min;
            "start of source".clone_into(&mut min_reason);
        }
    }
    let max_start = end - MIN_CLIP_SECONDS;
    if to < min_start - EPS {
        return Err(VideoError::Invalid(format!(
            "clip \"{clip_id}\": cannot trim start to {to:.2}s ({min_reason} at {min_start:.2}s); choose start in [{min_start:.2}, {max_start:.2}]"
        )));
    }
    if to > max_start + EPS {
        return Err(VideoError::Invalid(format!(
            "clip \"{clip_id}\": cannot trim start to {to:.2}s (minimum duration is {MIN_CLIP_SECONDS}s); choose start in [{min_start:.2}, {max_start:.2}]"
        )));
    }
    let delta = to - clip.start;
    let next_duration = end - to;
    let next_trim_in = if is_source_bound(clip.kind) {
        (clip.trim_in + delta).max(0.0)
    } else {
        0.0
    };
    let next_kfs = shift_keyframes_for_start_trim(&clip.keyframes, delta, next_duration);
    let target = &mut s.tracks[ti].clips[ci];
    target.start = to;
    target.duration = next_duration;
    target.trim_in = next_trim_in;
    target.keyframes = next_kfs;
    Ok(())
}

fn trim_end(s: &mut VideoSpec, ti: usize, ci: usize, to: f64) -> Result<()> {
    let clip = s.tracks[ti].clips[ci].clone();
    let clip_id = clip.id.as_str();
    let src_len = source_length(s, &clip);
    let end = clip.end();

    let mut next_start = f64::INFINITY;
    let mut next_id: Option<&str> = None;
    for other in &s.tracks[ti].clips {
        if other.id == clip.id {
            continue;
        }
        if other.start >= end - EPS && other.start < next_start {
            next_start = other.start;
            next_id = Some(other.id.as_str());
        }
    }
    let min_end = clip.start + MIN_CLIP_SECONDS;
    let mut max_end = next_start;
    let mut max_reason = next_id.map_or_else(
        || "end of timeline".to_owned(),
        |id| format!("start of clip \"{id}\""),
    );
    if let Some(len) = src_len {
        let src_max = clip.start + (len - clip.trim_in);
        if src_max <= max_end + EPS {
            max_end = src_max;
            max_reason = format!("end of source ({len:.2}s)");
        }
    }
    if to < min_end - EPS {
        let range = if max_end.is_finite() {
            format!("in [{min_end:.2}, {max_end:.2}]")
        } else {
            format!(">= {min_end:.2}")
        };
        return Err(VideoError::Invalid(format!(
            "clip \"{clip_id}\": cannot trim end to {to:.2}s (minimum duration is {MIN_CLIP_SECONDS}s); choose end {range}"
        )));
    }
    if to > max_end + EPS {
        return Err(VideoError::Invalid(format!(
            "clip \"{clip_id}\": cannot trim end to {to:.2}s ({max_reason} at {max_end:.2}s); choose end in [{min_end:.2}, {max_end:.2}]"
        )));
    }
    let next_duration = to - clip.start;
    let next_kfs = clamp_keyframes_for_end_trim(&clip.keyframes, next_duration);
    let target = &mut s.tracks[ti].clips[ci];
    target.duration = next_duration;
    target.keyframes = next_kfs;
    Ok(())
}
