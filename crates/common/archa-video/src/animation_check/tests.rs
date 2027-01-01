use super::*;
use crate::animation::{ClipEffect, EffectKind, Keyframe, Transition, TransitionKind};
use crate::spec::{Aspect, CameraSpec, ParamSpec, ParamValue, Shot, VideoSpec, VideoStyle};
use crate::timeline::{Clip, ClipKind, ClipLayout, TextStyle, Track};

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
        volume: 1.0,
        muted: false,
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
