//! Cleans up stale keyframes and transitions after timeline/shot reconciliation.

use std::collections::BTreeMap;

use crate::animation_check::{ADJACENT_EPS, TIME_EPS, resolve_property};
use crate::effects::catalogue;
use crate::spec::VideoSpec;
use crate::timeline::Clip;

/// Drops invalid/out-of-range keyframes (clamping `duration < t <= duration + 1e-6`),
/// drops keyframes for missing shot params or removed effects, and drops or shrinks
/// transitions whose clips are missing, separated or shorter than the transition.
pub fn sanitize(spec: &mut VideoSpec) {
    let snapshot = spec.clone();
    for (ti, track) in spec.tracks.iter_mut().enumerate() {
        for (ci, clip) in track.clips.iter_mut().enumerate() {
            let ref_clip = &snapshot.tracks[ti].clips[ci];
            let dur = clip.duration;
            clip.keyframes.retain(|prop, kfs| {
                if resolve_property(&snapshot, ref_clip, prop).is_none() {
                    return false;
                }
                kfs.retain_mut(|kf| {
                    if !kf.t.is_finite() || kf.t < 0.0 || kf.t > dur + TIME_EPS {
                        return false;
                    }
                    if kf.t > dur {
                        kf.t = dur;
                    }
                    true
                });
                !kfs.is_empty()
            });
        }
    }

    let bounds = &catalogue().transition_duration;
    let mut clip_map: BTreeMap<&str, (&str, &Clip)> = BTreeMap::new();
    for track in &snapshot.tracks {
        for clip in &track.clips {
            clip_map.insert(clip.id.as_str(), (track.id.as_str(), clip));
        }
    }

    spec.transitions.retain_mut(|tr| {
        let (Some((ft, fc)), Some((tt, tc))) =
            (clip_map.get(tr.from.as_str()), clip_map.get(tr.to.as_str()))
        else {
            return false;
        };
        if ft != tt || (fc.end() - tc.start).abs() > ADJACENT_EPS {
            return false;
        }
        let limit = fc.duration.min(tc.duration).min(bounds.max);
        if limit < bounds.min - TIME_EPS {
            return false;
        }
        if tr.duration > limit {
            tr.duration = limit;
        }
        tr.duration.is_finite() && tr.duration >= bounds.min - TIME_EPS
    });
}
