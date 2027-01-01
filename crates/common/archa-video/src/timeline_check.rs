//! Validation of `tracks`: every problem is reported at once, in words the agent can act on.

use std::collections::BTreeSet;

use crate::spec::VideoSpec;
use crate::timeline::{Clip, ClipKind};
use crate::upgrade::MIN_CLIP_SECONDS;
use crate::validate::is_safe_id;

pub const MAX_TRACKS: usize = 16;
pub const MAX_CLIPS: usize = 200;
const EPS: f64 = 1e-6;

#[must_use]
pub fn timeline_issues(spec: &VideoSpec) -> Vec<String> {
    let mut issues = Vec::new();
    if spec.tracks.len() > MAX_TRACKS {
        issues.push(format!(
            "at most {MAX_TRACKS} tracks, got {}",
            spec.tracks.len()
        ));
    }
    let total: usize = spec.tracks.iter().map(|t| t.clips.len()).sum();
    if total > MAX_CLIPS {
        issues.push(format!("at most {MAX_CLIPS} clips, got {total}"));
    }
    let mut ids = BTreeSet::new();
    for track in &spec.tracks {
        if !is_safe_id(&track.id) || !ids.insert(format!("track:{}", track.id)) {
            issues.push(format!(
                "track id \"{}\" is not usable or is duplicated",
                track.id
            ));
        }
        let mut ordered: Vec<&Clip> = track.clips.iter().collect();
        ordered.sort_by(|a, b| a.start.total_cmp(&b.start));
        for pair in ordered.windows(2) {
            if pair[0].end() > pair[1].start + EPS {
                issues.push(format!(
                    "clips \"{}\" and \"{}\" overlap on track \"{}\"",
                    pair[0].id, pair[1].id, track.id
                ));
            }
        }
        for clip in &track.clips {
            if !ids.insert(format!("clip:{}", clip.id)) {
                issues.push(format!("duplicate clip id \"{}\"", clip.id));
            }
            issues.extend(clip_issues(spec, clip));
        }
    }
    issues.extend(crate::animation_check::animation_issues(spec));
    issues
}

fn clip_issues(spec: &VideoSpec, clip: &Clip) -> Vec<String> {
    let id = &clip.id;
    let mut issues = Vec::new();
    if !is_safe_id(id) {
        issues.push(format!(
            "clip id \"{id}\" must use letters, digits, - and _ only"
        ));
    }
    let finite = [
        clip.start,
        clip.duration,
        clip.trim_in,
        clip.layout.x,
        clip.layout.y,
    ]
    .iter()
    .all(|n| n.is_finite());
    if !finite || clip.start < 0.0 || clip.trim_in < 0.0 || clip.duration < MIN_CLIP_SECONDS - EPS {
        issues.push(format!(
            "clip \"{id}\": start and trim must be >= 0 and duration >= {MIN_CLIP_SECONDS}s"
        ));
    }
    if !(0.0..=1.0).contains(&clip.layout.opacity)
        || clip.layout.scale.is_nan()
        || clip.layout.scale <= 0.0
    {
        issues.push(format!(
            "clip \"{id}\": opacity must be 0..1 and scale above 0"
        ));
    }
    if !(0.0..=crate::timeline::MAX_VOLUME).contains(&clip.volume) {
        issues.push(format!(
            "clip \"{id}\": volume must be between 0 and {}",
            crate::timeline::MAX_VOLUME
        ));
    }
    match clip.kind {
        ClipKind::Scene => match clip.shot_id.as_deref() {
            Some(shot_id) => match spec.shots.iter().find(|s| s.id == shot_id) {
                None => issues.push(format!("clip \"{id}\": unknown shot \"{shot_id}\"")),
                Some(shot) if clip.trim_in + clip.duration > shot.duration + EPS => {
                    issues.push(format!(
                        "clip \"{id}\": runs past the end of shot \"{shot_id}\" ({:.2}s)",
                        shot.duration
                    ));
                }
                Some(_) => {}
            },
            None => issues.push(format!("scene clip \"{id}\" needs `shotId`")),
        },
        ClipKind::Text => match &clip.text {
            Some(t) if !t.content.trim().is_empty() && t.size > 0.0 => {}
            _ => issues.push(format!(
                "text clip \"{id}\" needs non-empty `text.content` and a size"
            )),
        },
        ClipKind::Video | ClipKind::Image | ClipKind::Audio => match clip.asset_path.as_deref() {
            Some(p) if is_library_path(p) => {
                if clip
                    .source_duration
                    .is_some_and(|d| clip.trim_in + clip.duration > d + EPS)
                {
                    issues.push(format!(
                        "clip \"{id}\": runs past the end of its source file"
                    ));
                }
            }
            _ => issues.push(format!(
                "clip \"{id}\" needs a library `assetPath` like images/photo.png"
            )),
        },
    }
    issues
}

/// A relative library path: no `..`, no absolute or drive paths, no backslashes.
fn is_library_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains(':')
        && path
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::{ClipLayout, Track};

    fn clip(id: &str, start: f64, duration: f64) -> Clip {
        Clip {
            id: id.to_owned(),
            kind: ClipKind::Image,
            name: String::new(),
            start,
            duration,
            trim_in: 0.0,
            shot_id: None,
            source_duration: None,
            asset_path: Some("images/a.png".to_owned()),
            text: None,
            layout: ClipLayout::default(),
            keyframes: std::collections::BTreeMap::new(),
            effects: Vec::new(),
            volume: 1.0,
            muted: false,
        }
    }

    fn spec_with(clips: Vec<Clip>) -> VideoSpec {
        let mut spec: VideoSpec = serde_json::from_str(
            r#"{"id":"v1","name":"n","aspect":{"width":16,"height":9},"fps":30,"shots":[]}"#,
        )
        .unwrap();
        spec.tracks = vec![Track {
            id: "t2".to_owned(),
            name: "x".to_owned(),
            hidden: false,
            clips,
        }];
        spec
    }

    #[test]
    fn a_clean_track_has_no_issues() {
        assert!(
            timeline_issues(&spec_with(vec![clip("a", 0.0, 1.0), clip("b", 1.0, 1.0)])).is_empty()
        );
    }

    #[test]
    fn overlaps_and_bad_paths_are_reported() {
        let mut bad = clip("b", 0.5, 1.0);
        bad.asset_path = Some("../secret.png".to_owned());
        let issues = timeline_issues(&spec_with(vec![clip("a", 0.0, 1.0), bad]));
        assert!(issues.iter().any(|i| i.contains("overlap")));
        assert!(issues.iter().any(|i| i.contains("assetPath")));
    }

    #[test]
    fn a_scene_clip_must_name_a_known_shot() {
        let mut c = clip("s", 0.0, 1.0);
        c.kind = ClipKind::Scene;
        c.asset_path = None;
        c.shot_id = Some("nope".to_owned());
        assert!(
            timeline_issues(&spec_with(vec![c]))
                .iter()
                .any(|i| i.contains("unknown shot"))
        );
    }
}
