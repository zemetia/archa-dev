//! Keeps `tracks` consistent with `shots`: builds the timeline of an older file (shots back to back on one track),
//! and after any change to the shots adds, drops and clamps the `scene` clips that play them. Idempotent.

use crate::spec::{SPEC_VERSION, Shot, VideoSpec};
use crate::timeline::{Clip, ClipKind, ClipLayout, Track};

/// Shortest clip the editor allows, in seconds.
pub const MIN_CLIP_SECONDS: f64 = 0.1;
const EPS: f64 = 1e-6;
const SCENE_TRACK_ID: &str = "t1";

/// Brings a spec of any version up to [`SPEC_VERSION`]. Safe to call again.
pub fn upgrade(spec: &mut VideoSpec) {
    reconcile(spec);
    spec.version = SPEC_VERSION;
}

/// Makes the scene clips match the shots: a clip of a missing shot goes, a clip longer than its source is clamped,
/// a shot without any clip gets one at the end of the scene track.
pub fn reconcile(spec: &mut VideoSpec) {
    let shots = spec.shots.clone();
    for track in &mut spec.tracks {
        track.clips.retain_mut(|clip| {
            if clip.kind != ClipKind::Scene {
                return true;
            }
            let Some(shot) = clip
                .shot_id
                .as_ref()
                .and_then(|id| shots.iter().find(|s| &s.id == id))
            else {
                return false;
            };
            clamp_to_source(clip, shot);
            clip.duration >= MIN_CLIP_SECONDS - EPS
        });
    }
    for shot in &shots {
        let used = spec
            .tracks
            .iter()
            .flat_map(|t| &t.clips)
            .any(|c| c.shot_id.as_deref() == Some(shot.id.as_str()));
        if !used {
            append_scene_clip(spec, shot);
        }
    }
    crate::animate::sanitize(spec);
}

fn clamp_to_source(clip: &mut Clip, shot: &Shot) {
    clip.trim_in = clip
        .trim_in
        .clamp(0.0, (shot.duration - MIN_CLIP_SECONDS).max(0.0));
    clip.duration = clip.duration.min(shot.duration - clip.trim_in);
}

fn append_scene_clip(spec: &mut VideoSpec, shot: &Shot) {
    let index = spec
        .tracks
        .iter()
        .position(|t| t.clips.iter().any(|c| c.kind == ClipKind::Scene))
        .or_else(|| spec.tracks.iter().position(|t| t.id == SCENE_TRACK_ID));
    let index = index.unwrap_or_else(|| {
        spec.tracks.insert(
            0,
            Track {
                id: unique_track_id(spec),
                name: "Scenes".to_owned(),
                hidden: false,
                clips: Vec::new(),
            },
        );
        0
    });
    let id = unique_clip_id(spec, &format!("c-{}", shot.id));
    let track = &mut spec.tracks[index];
    let start = track.clips.iter().map(Clip::end).fold(0.0, f64::max);
    track.clips.push(Clip {
        id,
        kind: ClipKind::Scene,
        name: shot.title.clone(),
        start,
        duration: shot.duration,
        trim_in: 0.0,
        shot_id: Some(shot.id.clone()),
        asset_path: None,
        source_duration: None,
        text: None,
        layout: ClipLayout::default(),
        keyframes: std::collections::BTreeMap::new(),
        effects: Vec::new(),
        volume: 1.0,
        muted: false,
    });
}

fn unique_track_id(spec: &VideoSpec) -> String {
    if spec.tracks.iter().all(|t| t.id != SCENE_TRACK_ID) {
        return SCENE_TRACK_ID.to_owned();
    }
    (2..=u32::MAX)
        .map(|n| format!("t{n}"))
        .find(|id| spec.tracks.iter().all(|t| &t.id != id))
        .unwrap_or_default()
}

fn unique_clip_id(spec: &VideoSpec, base: &str) -> String {
    let taken = |id: &str| {
        spec.tracks
            .iter()
            .flat_map(|t| &t.clips)
            .any(|c| c.id == id)
    };
    if !taken(base) {
        return base.to_owned();
    }
    (2..=u32::MAX)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken(id))
        .unwrap_or_default()
}

/// The source of a shot changed length (`old` to `new` seconds): scene clips that played the whole old source follow
/// it, and the clips after them on the same track move by the difference so nothing overlaps.
pub fn retime_shot(spec: &mut VideoSpec, shot_id: &str, old: f64, new: f64) {
    if (old - new).abs() < EPS {
        return;
    }
    let delta = new - old;
    for track in &mut spec.tracks {
        let followed: Vec<(f64, String)> = track
            .clips
            .iter()
            .filter(|c| {
                c.shot_id.as_deref() == Some(shot_id)
                    && c.trim_in.abs() < EPS
                    && (c.duration - old).abs() < EPS
            })
            .map(|c| (c.start, c.id.clone()))
            .collect();
        // Later clips first, so earlier shifts do not move what was already handled.
        for (start, id) in followed.into_iter().rev() {
            for clip in &mut track.clips {
                if clip.id == id {
                    clip.duration = new;
                } else if clip.start >= start + old - EPS {
                    clip.start = (clip.start + delta).max(0.0);
                }
            }
        }
    }
    reconcile(spec);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{Aspect, CameraSpec, VideoStyle};
    use std::collections::BTreeMap;

    fn shot(id: &str, duration: f64) -> Shot {
        Shot {
            id: id.to_owned(),
            title: id.to_uppercase(),
            description: String::new(),
            duration,
            camera: CameraSpec {
                preset: "orbit".to_owned(),
                speed: 1.0,
                distance: 1.0,
                easing: "linear".to_owned(),
                extra: BTreeMap::new(),
            },
            params: Vec::new(),
            assets: Vec::new(),
        }
    }

    fn legacy(shots: Vec<Shot>) -> VideoSpec {
        VideoSpec {
            id: "v1".to_owned(),
            name: "Old".to_owned(),
            prompt: String::new(),
            aspect: Aspect {
                width: 16,
                height: 9,
            },
            resolution: 1080,
            fps: 30,
            style: VideoStyle::ThreeD,
            shots,
            version: 1,
            tracks: Vec::new(),
            transitions: Vec::new(),
            poster: None,
        }
    }

    fn clips(spec: &VideoSpec) -> Vec<(&str, f64, f64)> {
        spec.tracks[0]
            .clips
            .iter()
            .map(|c| (c.id.as_str(), c.start, c.duration))
            .collect()
    }

    #[test]
    fn an_old_spec_gets_one_track_with_the_shots_back_to_back() {
        let mut spec = legacy(vec![shot("a", 2.0), shot("b", 3.0)]);
        upgrade(&mut spec);
        assert_eq!(spec.version, SPEC_VERSION);
        assert_eq!(spec.tracks.len(), 1);
        assert_eq!(clips(&spec), vec![("c-a", 0.0, 2.0), ("c-b", 2.0, 3.0)]);
        assert!((spec.duration() - 5.0).abs() < EPS);
    }

    #[test]
    fn a_file_without_version_or_tracks_still_parses_and_upgrades() {
        let json = r#"{"id":"v1","name":"Old","aspect":{"width":9,"height":16},"fps":30,"shots":[
            {"id":"a","title":"A","duration":2,"camera":{"preset":"orbit","speed":1,"distance":1,"easing":"linear"}}]}"#;
        let mut spec: VideoSpec = serde_json::from_str(json).unwrap();
        assert_eq!((spec.version, spec.tracks.len()), (1, 0));
        upgrade(&mut spec);
        assert_eq!(clips(&spec), vec![("c-a", 0.0, 2.0)]);
    }

    #[test]
    fn upgrading_twice_changes_nothing() {
        let mut spec = legacy(vec![shot("a", 2.0), shot("b", 3.0)]);
        upgrade(&mut spec);
        let once = spec.clone();
        upgrade(&mut spec);
        assert_eq!(spec, once);
    }

    #[test]
    fn a_new_shot_is_appended_and_a_removed_shot_loses_its_clips() {
        let mut spec = legacy(vec![shot("a", 2.0)]);
        upgrade(&mut spec);
        spec.shots.push(shot("b", 1.5));
        spec.shots.remove(0);
        upgrade(&mut spec);
        assert_eq!(clips(&spec), vec![("c-b", 0.0, 1.5)]);
    }

    #[test]
    fn a_clip_longer_than_its_source_is_clamped() {
        let mut spec = legacy(vec![shot("a", 4.0)]);
        upgrade(&mut spec);
        spec.shots[0].duration = 2.0;
        upgrade(&mut spec);
        assert_eq!(clips(&spec), vec![("c-a", 0.0, 2.0)]);
    }

    #[test]
    fn retime_follows_the_source_and_ripples_later_clips() {
        let mut spec = legacy(vec![shot("a", 2.0), shot("b", 3.0)]);
        upgrade(&mut spec);
        spec.shots[0].duration = 4.0;
        retime_shot(&mut spec, "a", 2.0, 4.0);
        assert_eq!(clips(&spec), vec![("c-a", 0.0, 4.0), ("c-b", 4.0, 3.0)]);
    }

    #[test]
    fn retime_leaves_a_trimmed_clip_alone() {
        let mut spec = legacy(vec![shot("a", 4.0)]);
        upgrade(&mut spec);
        spec.tracks[0].clips[0].duration = 1.0;
        spec.shots[0].duration = 6.0;
        retime_shot(&mut spec, "a", 4.0, 6.0);
        assert_eq!(clips(&spec), vec![("c-a", 0.0, 1.0)]);
    }

    #[test]
    fn a_v2_spec_upgrades_to_v3_without_emitting_empty_fields() {
        let json = r#"{
            "id": "v2proj",
            "name": "Stage C1",
            "aspect": { "width": 16, "height": 9 },
            "fps": 30,
            "version": 2,
            "shots": [
                {
                    "id": "s1",
                    "title": "Intro",
                    "duration": 3.0,
                    "camera": { "preset": "orbit", "speed": 1.0, "distance": 1.0, "easing": "linear" }
                }
            ],
            "tracks": [
                {
                    "id": "t1",
                    "name": "Scenes",
                    "hidden": false,
                    "clips": [
                        {
                            "id": "c-s1",
                            "kind": "scene",
                            "name": "Intro",
                            "start": 0.0,
                            "duration": 3.0,
                            "trimIn": 0.0,
                            "shotId": "s1",
                            "layout": { "x": 0.5, "y": 0.5, "scale": 1.0, "rotation": 0.0, "opacity": 1.0 }
                        }
                    ]
                }
            ]
        }"#;
        let mut spec: VideoSpec = serde_json::from_str(json).unwrap();
        assert_eq!(spec.version, 2);
        let original_tracks = spec.tracks.clone();
        upgrade(&mut spec);
        assert_eq!(spec.version, 3);
        assert_eq!(spec.tracks, original_tracks);
        assert!(spec.transitions.is_empty());

        let out = serde_json::to_string(&spec).unwrap();
        assert!(!out.contains("\"keyframes\""));
        assert!(!out.contains("\"effects\""));
        assert!(!out.contains("\"transitions\""));
    }

    #[test]
    fn a_v1_spec_upgrades_directly_to_v3() {
        let mut spec = legacy(vec![shot("a", 2.0), shot("b", 1.5)]);
        upgrade(&mut spec);
        assert_eq!(spec.version, 3);
        assert_eq!(clips(&spec), vec![("c-a", 0.0, 2.0), ("c-b", 2.0, 1.5)]);
        assert!(spec.transitions.is_empty());
    }
}
