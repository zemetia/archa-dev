//! Integration tests for VideoStore round-trips with keyframes, effects and transitions.

use std::collections::BTreeMap;

use archa_video::animate::{add_effect, add_keyframe, set_transition};
use archa_video::animation::{EffectKind, TransitionKind};
use archa_video::timeline::{Clip, ClipKind, ClipLayout, Track};
use archa_video::{
    Aspect, CameraSpec, ParamValue, SPEC_VERSION, Shot, VideoError, VideoProject, VideoSpec,
    VideoStore, VideoStyle,
};

fn scene_clip(id: &str, name: &str, start: f64) -> Clip {
    Clip {
        id: id.to_owned(),
        kind: ClipKind::Scene,
        name: name.to_owned(),
        start,
        duration: 2.0,
        trim_in: 0.0,
        shot_id: Some("s1".to_owned()),
        source_duration: None,
        asset_path: None,
        text: None,
        layout: ClipLayout::default(),
        keyframes: BTreeMap::new(),
        effects: Vec::new(),
        volume: 1.0,
        muted: false,
    }
}

fn sample_project() -> VideoProject {
    let shot = Shot {
        id: "s1".to_owned(),
        title: "Hero".to_owned(),
        description: String::new(),
        duration: 5.0,
        camera: CameraSpec {
            preset: "orbit".to_owned(),
            speed: 1.0,
            distance: 1.0,
            easing: "easeInOut".to_owned(),
            extra: BTreeMap::new(),
        },
        params: Vec::new(),
        assets: Vec::new(),
    };
    let mut spec = VideoSpec {
        id: "anim-proj".to_owned(),
        name: "Animated".to_owned(),
        prompt: String::new(),
        aspect: Aspect {
            width: 16,
            height: 9,
        },
        resolution: 1080,
        fps: 30,
        style: VideoStyle::ThreeD,
        shots: vec![shot],
        version: SPEC_VERSION,
        tracks: vec![Track {
            id: "t1".to_owned(),
            name: "Scenes".to_owned(),
            hidden: false,
            clips: vec![
                scene_clip("c1", "First", 0.0),
                scene_clip("c2", "Second", 2.0),
            ],
        }],
        transitions: Vec::new(),
        poster: None,
    };

    add_keyframe(
        &mut spec,
        "c1",
        "opacity",
        0.0,
        ParamValue::Number(0.0),
        "linear",
    )
    .unwrap();
    add_keyframe(
        &mut spec,
        "c1",
        "opacity",
        1.0,
        ParamValue::Number(1.0),
        "easeInOut",
    )
    .unwrap();
    let fx_id = add_effect(&mut spec, "c1", EffectKind::Blur).unwrap();
    add_keyframe(
        &mut spec,
        "c1",
        &format!("fx.{fx_id}.amount"),
        0.5,
        ParamValue::Number(0.4),
        "cubic",
    )
    .unwrap();
    set_transition(
        &mut spec,
        "c1",
        "c2",
        TransitionKind::Crossfade,
        0.8,
        "easeInOut",
    )
    .unwrap();

    VideoProject {
        spec,
        scenes: BTreeMap::from([("s1".to_owned(), "function renderAt(t, ctx) {}".to_owned())]),
    }
}

#[test]
fn animated_project_round_trips_through_store() {
    let tmp = tempfile::tempdir().unwrap();
    let store = VideoStore::new(tmp.path().join("videos"), tmp.path().join("cache"));
    let project = sample_project();
    store.save(&project).unwrap();
    let loaded = store.load("anim-proj").unwrap();
    assert_eq!(loaded, project);
}

#[test]
fn store_rejects_invalid_animation_with_readable_message() {
    let tmp = tempfile::tempdir().unwrap();
    let store = VideoStore::new(tmp.path().join("videos"), tmp.path().join("cache"));
    let mut project = sample_project();
    project.spec.transitions[0].duration = 99.0;
    let err = store.save(&project).unwrap_err();
    match err {
        VideoError::Invalid(msg) => {
            assert!(msg.contains("tr-1"), "expected transition id in: {msg}");
            assert!(msg.contains("duration"), "expected duration in: {msg}");
        }
        other => panic!("expected Invalid, got {other:?}"),
    }
}
