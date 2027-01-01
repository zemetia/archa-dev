use std::collections::BTreeMap;

use crate::animation::{EffectKind, Keyframe, TransitionKind};
use crate::spec::{Aspect, CameraSpec, ParamSpec, ParamValue, Shot, VideoSpec, VideoStyle};
use crate::timeline::{Clip, ClipKind, ClipLayout, TextStyle, Track};

use super::*;

fn make_spec() -> VideoSpec {
    VideoSpec {
        id: "v1".to_owned(),
        name: "Demo".to_owned(),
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
                key: "glow".to_owned(),
                label: "Glow".to_owned(),
                value: ParamValue::Number(0.5),
                min: Some(0.0),
                max: Some(2.0),
                step: Some(0.1),
            }],
            assets: Vec::new(),
        }],
        version: crate::spec::SPEC_VERSION,
        tracks: vec![Track {
            id: "t1".to_owned(),
            name: "Main".to_owned(),
            hidden: false,
            clips: vec![
                Clip {
                    id: "c1".to_owned(),
                    kind: ClipKind::Scene,
                    name: "Scene 1".to_owned(),
                    start: 0.0,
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
                },
                Clip {
                    id: "c2".to_owned(),
                    kind: ClipKind::Scene,
                    name: "Scene 2".to_owned(),
                    start: 2.0,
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
                },
                Clip {
                    id: "txt".to_owned(),
                    kind: ClipKind::Text,
                    name: "Title".to_owned(),
                    start: 4.5,
                    duration: 1.5,
                    trim_in: 0.0,
                    shot_id: None,
                    source_duration: None,
                    asset_path: None,
                    text: Some(TextStyle {
                        content: "Hello".to_owned(),
                        size: 0.08,
                        color: "#ffffff".to_owned(),
                        weight: 700,
                    }),
                    layout: ClipLayout::default(),
                    keyframes: BTreeMap::new(),
                    effects: Vec::new(),
                    volume: 1.0,
                    muted: false,
                },
            ],
        }],
        transitions: Vec::new(),
        poster: None,
    }
}

#[test]
fn add_replace_move_and_remove_keyframes() {
    let mut spec = make_spec();
    add_keyframe(
        &mut spec,
        "c1",
        "opacity",
        1.0,
        ParamValue::Number(0.8),
        "linear",
    )
    .unwrap();
    add_keyframe(
        &mut spec,
        "c1",
        "opacity",
        0.2,
        ParamValue::Number(0.0),
        "easeIn",
    )
    .unwrap();
    assert_eq!(spec.tracks[0].clips[0].keyframes["opacity"][0].t, 0.2);

    // Replace within 1e-3 keeps old timestamp.
    add_keyframe(
        &mut spec,
        "c1",
        "opacity",
        0.2005,
        ParamValue::Number(0.1),
        "cubic",
    )
    .unwrap();
    let kfs = &spec.tracks[0].clips[0].keyframes["opacity"];
    assert_eq!(kfs.len(), 2);
    assert_eq!(kfs[0].t, 0.2);
    assert_eq!(kfs[0].value, ParamValue::Number(0.1));
    assert_eq!(kfs[0].easing, "cubic");

    move_keyframe(&mut spec, "c1", "opacity", 0.2, 1.5).unwrap();
    assert_eq!(spec.tracks[0].clips[0].keyframes["opacity"][1].t, 1.5);

    set_keyframe_easing(&mut spec, "c1", "opacity", 1.0, "expo").unwrap();
    assert_eq!(
        spec.tracks[0].clips[0].keyframes["opacity"][0].easing,
        "expo"
    );

    remove_keyframe(&mut spec, "c1", "opacity", 1.0).unwrap();
    remove_keyframe(&mut spec, "c1", "opacity", 1.5).unwrap();
    assert!(!spec.tracks[0].clips[0].keyframes.contains_key("opacity"));
}

#[test]
fn invalid_edit_leaves_spec_unchanged() {
    let mut spec = make_spec();
    let before = spec.clone();
    assert!(
        add_keyframe(
            &mut spec,
            "c1",
            "opacity",
            0.0,
            ParamValue::Number(2.0),
            "linear"
        )
        .is_err()
    );
    assert_eq!(spec, before);

    assert!(add_effect(&mut spec, "c1", EffectKind::TextIn).is_err());
    assert_eq!(spec, before);
}

#[test]
fn add_edit_and_remove_effect_cascades_keyframes() {
    let mut spec = make_spec();
    let id = add_effect(&mut spec, "c1", EffectKind::Blur).unwrap();
    assert_eq!(id, "fx-blur-1");
    set_effect_param(&mut spec, "c1", &id, "amount", 0.7).unwrap();
    add_keyframe(
        &mut spec,
        "c1",
        "fx.fx-blur-1.amount",
        0.5,
        ParamValue::Number(0.9),
        "linear",
    )
    .unwrap();

    remove_effect(&mut spec, "c1", &id).unwrap();
    assert!(spec.tracks[0].clips[0].effects.is_empty());
    assert!(
        !spec.tracks[0].clips[0]
            .keyframes
            .contains_key("fx.fx-blur-1.amount")
    );

    let tid = add_effect(&mut spec, "txt", EffectKind::TextIn).unwrap();
    assert_eq!(spec.tracks[0].clips[2].effects[0].variant, "fade");
    set_effect_variant(&mut spec, "txt", &tid, "pop").unwrap();
    set_effect_easing(&mut spec, "txt", &tid, "easeOut").unwrap();
    assert_eq!(spec.tracks[0].clips[2].effects[0].variant, "pop");
    assert_eq!(spec.tracks[0].clips[2].effects[0].easing, "easeOut");
}

#[test]
fn set_replace_and_remove_transition() {
    let mut spec = make_spec();
    let id = set_transition(
        &mut spec,
        "c1",
        "c2",
        TransitionKind::Crossfade,
        0.8,
        "easeInOut",
    )
    .unwrap();
    assert_eq!(id, "tr-1");
    let id2 = set_transition(
        &mut spec,
        "c1",
        "c2",
        TransitionKind::SlideLeft,
        0.5,
        "linear",
    )
    .unwrap();
    assert_eq!(id2, "tr-1");
    assert_eq!(spec.transitions.len(), 1);
    assert_eq!(spec.transitions[0].kind, TransitionKind::SlideLeft);
    remove_transition(&mut spec, &id).unwrap();
    assert!(spec.transitions.is_empty());
}

#[test]
fn sanitize_clamps_and_drops_stale_state() {
    let mut spec = make_spec();
    let clip = &mut spec.tracks[0].clips[0];
    clip.keyframes.insert(
        "opacity".to_owned(),
        vec![
            Keyframe {
                t: 2.0 + 5e-7,
                value: ParamValue::Number(0.5),
                easing: "linear".to_owned(),
            },
            Keyframe {
                t: 3.0,
                value: ParamValue::Number(1.0),
                easing: "linear".to_owned(),
            },
        ],
    );
    clip.keyframes.insert(
        "param.missing".to_owned(),
        vec![Keyframe {
            t: 0.0,
            value: ParamValue::Number(1.0),
            easing: "linear".to_owned(),
        }],
    );
    spec.transitions.push(crate::animation::Transition {
        id: "tr-1".to_owned(),
        from: "c1".to_owned(),
        to: "c2".to_owned(),
        kind: TransitionKind::Crossfade,
        duration: 1.8,
        easing: String::new(),
    });
    // Clamp/drop keyframes against c1's current duration (2.0).
    sanitize(&mut spec);
    let clip = &spec.tracks[0].clips[0];
    assert_eq!(clip.keyframes["opacity"].len(), 1);
    assert!((clip.keyframes["opacity"][0].t - 2.0).abs() < 1e-12);
    assert!(!clip.keyframes.contains_key("param.missing"));

    // Shorten c1 so the transition must shrink to min(from.duration, to.duration).
    spec.tracks[0].clips[0].duration = 1.0;
    spec.tracks[0].clips[1].start = 1.0;
    sanitize(&mut spec);
    assert_eq!(spec.transitions.len(), 1);
    assert!((spec.transitions[0].duration - 1.0).abs() < 1e-9);
}
