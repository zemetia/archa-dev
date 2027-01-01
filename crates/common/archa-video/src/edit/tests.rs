use std::collections::BTreeMap;

use super::*;
use crate::animate::{add_effect, add_keyframe, set_transition};
use crate::animation::{EffectKind, TransitionKind};
use crate::spec::{Aspect, CameraSpec, ParamValue, SPEC_VERSION, Shot, VideoStyle};
use crate::timeline::{Clip, ClipKind, ClipLayout, TextStyle, Track};

fn shot(id: &str, duration: f64) -> Shot {
    Shot {
        id: id.to_owned(),
        title: format!("Shot {id}"),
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

fn empty_spec(shots: Vec<Shot>, tracks: Vec<Track>) -> VideoSpec {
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
        shots,
        version: SPEC_VERSION,
        tracks,
        transitions: Vec::new(),
        poster: None,
    }
}

fn scene_clip(id: &str, shot_id: &str, start: f64, duration: f64, trim_in: f64) -> Clip {
    Clip {
        id: id.to_owned(),
        kind: ClipKind::Scene,
        name: id.to_owned(),
        start,
        duration,
        trim_in,
        shot_id: Some(shot_id.to_owned()),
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

fn image_clip(id: &str, start: f64, duration: f64) -> Clip {
    Clip {
        id: id.to_owned(),
        kind: ClipKind::Image,
        name: id.to_owned(),
        start,
        duration,
        trim_in: 0.0,
        shot_id: None,
        source_duration: None,
        asset_path: Some("images/a.png".to_owned()),
        text: None,
        layout: ClipLayout::default(),
        keyframes: BTreeMap::new(),
        effects: Vec::new(),
        volume: 1.0,
        muted: false,
    }
}

fn audio_clip(id: &str, start: f64, duration: f64) -> Clip {
    Clip {
        id: id.to_owned(),
        kind: ClipKind::Audio,
        name: id.to_owned(),
        start,
        duration,
        trim_in: 0.0,
        shot_id: None,
        source_duration: Some(10.0),
        asset_path: Some("audio/bg.mp3".to_owned()),
        text: None,
        layout: ClipLayout::default(),
        keyframes: BTreeMap::new(),
        effects: Vec::new(),
        volume: 1.0,
        muted: false,
    }
}

fn text_clip(id: &str, start: f64, duration: f64, content: &str) -> Clip {
    Clip {
        id: id.to_owned(),
        kind: ClipKind::Text,
        name: content.to_owned(),
        start,
        duration,
        trim_in: 0.0,
        shot_id: None,
        source_duration: None,
        asset_path: None,
        text: Some(TextStyle {
            content: content.to_owned(),
            size: 0.08,
            color: "#ffffff".to_owned(),
            weight: 700,
        }),
        layout: ClipLayout::default(),
        keyframes: BTreeMap::new(),
        effects: Vec::new(),
        volume: 1.0,
        muted: false,
    }
}

fn track(id: &str, clips: Vec<Clip>) -> Track {
    Track {
        id: id.to_owned(),
        name: id.to_owned(),
        hidden: false,
        clips,
    }
}

fn new_clip(kind: ClipKind) -> NewClip {
    NewClip {
        id: None,
        kind,
        name: None,
        track_id: None,
        start: None,
        duration: None,
        trim_in: 0.0,
        shot_id: None,
        asset_path: None,
        source_duration: None,
        text: None,
        layout: None,
        volume: None,
    }
}

fn find_clip<'a>(spec: &'a VideoSpec, id: &str) -> &'a Clip {
    spec.tracks
        .iter()
        .flat_map(|t| &t.clips)
        .find(|c| c.id == id)
        .unwrap()
}

#[test]
fn track_add_set_remove_and_errors() {
    let mut spec = empty_spec(vec![shot("s1", 3.0)], vec![]);
    let t1 = add_track(&mut spec, None, None).unwrap();
    assert_eq!(t1, "t1");
    assert_eq!(spec.tracks[0].name, "Track 1");

    let t2 = add_track(&mut spec, Some("Base"), Some(0)).unwrap();
    assert_eq!(t2, "t2");
    assert_eq!(spec.tracks[0].id, "t2");
    assert_eq!(spec.tracks[0].name, "Base");

    // Out-of-range index is rejected atomically.
    let before = spec.clone();
    let err = add_track(&mut spec, Some("Bad"), Some(99))
        .unwrap_err()
        .to_string();
    assert!(err.contains("0..=2"));
    assert_eq!(spec, before);

    set_track(&mut spec, "t2", Some("Main"), Some(true)).unwrap();
    assert_eq!(spec.tracks[0].name, "Main");
    assert!(spec.tracks[0].hidden);

    let err = set_track(&mut spec, "missing", Some("X"), None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("missing"));
    assert_eq!(spec.tracks.len(), 2);

    // Put a scene clip on t2, then remove t2: shot stays in spec.shots.
    let mut nc = new_clip(ClipKind::Scene);
    nc.track_id = Some("t2".to_owned());
    nc.shot_id = Some("s1".to_owned());
    let cid = add_clip(&mut spec, nc).unwrap();
    assert!(cid.starts_with("c-scene-"));
    remove_track(&mut spec, "t2").unwrap();
    assert_eq!(spec.tracks.len(), 1);
    assert_eq!(spec.shots.len(), 1);
    assert_eq!(spec.shots[0].id, "s1");

    let err = remove_track(&mut spec, "nope").unwrap_err().to_string();
    assert!(err.contains("nope"));
}

#[test]
fn add_clip_defaults_and_track_selection() {
    let mut spec = empty_spec(vec![shot("s1", 4.0)], vec![]);

    let mut sc = new_clip(ClipKind::Scene);
    sc.shot_id = Some("s1".to_owned());
    let sc_id = add_clip(&mut spec, sc).unwrap();
    assert_eq!(spec.tracks[0].name, "Scenes");
    assert_eq!(find_clip(&spec, &sc_id).duration, 4.0);
    assert_eq!(find_clip(&spec, &sc_id).start, 0.0);

    let mut img = new_clip(ClipKind::Image);
    img.asset_path = Some("images/logo.png".to_owned());
    img.start = Some(1.0);
    let img_id = add_clip(&mut spec, img).unwrap();
    // Overlaps scene on t1 at 1.0, so a new "Overlay" track is created.
    assert_eq!(spec.tracks.len(), 2);
    assert_eq!(spec.tracks[1].name, "Overlay");
    assert_eq!(find_clip(&spec, &img_id).duration, 3.0);
    assert_eq!(find_clip(&spec, &img_id).name, "logo.png");

    let mut txt = new_clip(ClipKind::Text);
    txt.text = Some(TextStyle {
        content: "Hello".to_owned(),
        size: 0.08,
        color: "#ffffff".to_owned(),
        weight: 700,
    });
    let txt_id = add_clip(&mut spec, txt).unwrap();
    assert_eq!(find_clip(&spec, &txt_id).duration, 3.0);

    let mut aud = new_clip(ClipKind::Audio);
    aud.asset_path = Some("audio/music.mp3".to_owned());
    aud.source_duration = Some(6.0);
    aud.trim_in = 1.5;
    let aud_id = add_clip(&mut spec, aud).unwrap();
    assert_eq!(spec.tracks.last().unwrap().name, "Audio");
    assert!((find_clip(&spec, &aud_id).duration - 4.5).abs() < EPS);
}

#[test]
fn add_clip_rejects_bad_shot_overlap_and_audio_rules() {
    let mut spec = empty_spec(
        vec![shot("a", 3.0)],
        vec![
            track("t1", vec![image_clip("c-img-1", 0.0, 2.0)]),
            track("t2", vec![audio_clip("c-aud-1", 0.0, 3.0)]),
        ],
    );
    let before = spec.clone();

    let mut bad_shot = new_clip(ClipKind::Scene);
    bad_shot.shot_id = Some("missing".to_owned());
    let err = add_clip(&mut spec, bad_shot).unwrap_err().to_string();
    assert!(err.contains("missing") && err.contains('a'));
    assert_eq!(spec, before);

    let mut overlap = new_clip(ClipKind::Image);
    overlap.track_id = Some("t1".to_owned());
    overlap.start = Some(1.0);
    overlap.asset_path = Some("images/b.png".to_owned());
    let err = add_clip(&mut spec, overlap).unwrap_err().to_string();
    assert!(err.contains("overlap") && err.contains("c-img-1") && err.contains("2.00s"));
    assert_eq!(spec, before);

    let mut aud_on_img = new_clip(ClipKind::Audio);
    aud_on_img.track_id = Some("t1".to_owned());
    aud_on_img.asset_path = Some("audio/x.mp3".to_owned());
    let err = add_clip(&mut spec, aud_on_img).unwrap_err().to_string();
    assert!(err.contains("audio-only"));
    assert_eq!(spec, before);

    let mut img_on_aud = new_clip(ClipKind::Image);
    img_on_aud.track_id = Some("t2".to_owned());
    img_on_aud.asset_path = Some("images/x.png".to_owned());
    let err = add_clip(&mut spec, img_on_aud).unwrap_err().to_string();
    assert!(err.contains("audio-only"));
    assert_eq!(spec, before);
}

#[test]
fn split_mirrors_ts_and_preserves_keyframes_effects_transitions() {
    let mut spec = empty_spec(
        vec![shot("a", 5.0), shot("b", 2.0), shot("c", 2.0)],
        vec![track(
            "t1",
            vec![
                scene_clip("prev", "b", 0.0, 1.0, 0.0),
                scene_clip("c-a", "a", 1.0, 4.0, 0.5),
                scene_clip("next", "c", 5.0, 2.0, 0.0),
            ],
        )],
    );
    add_keyframe(
        &mut spec,
        "c-a",
        "opacity",
        0.0,
        ParamValue::Number(0.0),
        "linear",
    )
    .unwrap();
    add_keyframe(
        &mut spec,
        "c-a",
        "opacity",
        4.0,
        ParamValue::Number(1.0),
        "linear",
    )
    .unwrap();
    let fi = add_effect(&mut spec, "c-a", EffectKind::FadeIn).unwrap();
    let fo = add_effect(&mut spec, "c-a", EffectKind::FadeOut).unwrap();
    let blur = add_effect(&mut spec, "c-a", EffectKind::Blur).unwrap();
    let tr_in = set_transition(
        &mut spec,
        "prev",
        "c-a",
        TransitionKind::Crossfade,
        0.4,
        "linear",
    )
    .unwrap();
    let tr_out = set_transition(
        &mut spec,
        "c-a",
        "next",
        TransitionKind::Crossfade,
        0.4,
        "linear",
    )
    .unwrap();

    // Edge cases rejected atomically (matching split.test.ts).
    let before = spec.clone();
    for bad_at in [1.0, 1.1, 4.9, 5.0] {
        let err = split_clip(&mut spec, "c-a", bad_at)
            .unwrap_err()
            .to_string();
        assert!(err.contains("c-a") && err.contains("strictly between"));
        assert_eq!(spec, before);
    }

    let (left_id, right_id) = split_clip(&mut spec, "c-a", 3.0).unwrap();
    assert_eq!(left_id, "c-a");
    let left = find_clip(&spec, &left_id);
    let right = find_clip(&spec, &right_id);

    assert!((left.start - 1.0).abs() < EPS);
    assert!((left.duration - 2.0).abs() < EPS);
    assert!((left.trim_in - 0.5).abs() < EPS);
    assert!((right.start - 3.0).abs() < EPS);
    assert!((right.duration - 2.0).abs() < EPS);
    assert!((right.trim_in - 2.5).abs() < EPS);

    // Keyframe interpolated at cut offset 2.0 => 0.5 on both sides.
    let left_kfs = &left.keyframes["opacity"];
    let right_kfs = &right.keyframes["opacity"];
    assert_eq!(left_kfs.len(), 2);
    assert_eq!(right_kfs.len(), 2);
    assert_eq!(left_kfs[1].value, ParamValue::Number(0.5));
    assert_eq!(right_kfs[0].value, ParamValue::Number(0.5));
    assert!((right_kfs[0].t - 0.0).abs() < EPS);
    assert!((right_kfs[1].t - 2.0).abs() < EPS);

    // FadeIn stays left, FadeOut moves right, Blur copied to both.
    assert!(left.effects.iter().any(|e| e.id == fi));
    assert!(!left.effects.iter().any(|e| e.id == fo));
    assert!(left.effects.iter().any(|e| e.id == blur));
    assert!(!right.effects.iter().any(|e| e.id == fi));
    assert!(right.effects.iter().any(|e| e.id == fo));
    assert!(right.effects.iter().any(|e| e.id == blur));

    // Transitions follow the adjacent halves.
    let ti = spec.transitions.iter().find(|t| t.id == tr_in).unwrap();
    assert_eq!(ti.to, left_id);
    let to = spec.transitions.iter().find(|t| t.id == tr_out).unwrap();
    assert_eq!(to.from, right_id);
}

#[test]
fn split_image_keeps_trim_in_zero() {
    let mut spec = empty_spec(vec![], vec![track("t1", vec![image_clip("c-i", 0.0, 4.0)])]);
    let (_, right_id) = split_clip(&mut spec, "c-i", 1.5).unwrap();
    assert_eq!(find_clip(&spec, &right_id).trim_in, 0.0);
    assert!((find_clip(&spec, &right_id).duration - 2.5).abs() < EPS);
}

#[test]
fn trim_rejects_out_of_bounds_and_retimes_keyframes() {
    let mut spec = empty_spec(
        vec![shot("a", 5.0)],
        vec![track(
            "t1",
            vec![
                image_clip("prev", 0.0, 1.5),
                scene_clip("c-a", "a", 2.0, 2.0, 1.0),
                image_clip("next", 6.0, 1.0),
            ],
        )],
    );
    add_keyframe(
        &mut spec,
        "c-a",
        "opacity",
        0.0,
        ParamValue::Number(0.0),
        "linear",
    )
    .unwrap();
    add_keyframe(
        &mut spec,
        "c-a",
        "opacity",
        2.0,
        ParamValue::Number(1.0),
        "linear",
    )
    .unwrap();

    let before = spec.clone();
    // Before neighbour (1.5s).
    let err = trim_clip(&mut spec, "c-a", Edge::Start, 1.0)
        .unwrap_err()
        .to_string();
    assert!(err.contains("prev") && err.contains("1.50"));
    assert_eq!(spec, before);

    // Past end - 0.1s (3.9s).
    let err = trim_clip(&mut spec, "c-a", Edge::Start, 3.95)
        .unwrap_err()
        .to_string();
    assert!(err.contains("minimum duration"));
    assert_eq!(spec, before);

    // Valid start trim right: moves start 2.0 -> 3.0, trim_in 1.0 -> 2.0, kf interpolated at 1.0 => 0.5.
    trim_clip(&mut spec, "c-a", Edge::Start, 3.0).unwrap();
    let c = find_clip(&spec, "c-a");
    assert!((c.start - 3.0).abs() < EPS);
    assert!((c.duration - 1.0).abs() < EPS);
    assert!((c.trim_in - 2.0).abs() < EPS);
    assert_eq!(c.keyframes["opacity"][0].value, ParamValue::Number(0.5));

    // Past source end (3.0 + (5.0 - 2.0) = 6.0).
    let err = trim_clip(&mut spec, "c-a", Edge::End, 6.5)
        .unwrap_err()
        .to_string();
    assert!(err.contains("source") && err.contains("6.00"));

    // Valid end trim left: duration 1.0 -> 0.5, kf clamped at 0.5 with interpolated value 0.75.
    trim_clip(&mut spec, "c-a", Edge::End, 3.5).unwrap();
    let c = find_clip(&spec, "c-a");
    assert!((c.duration - 0.5).abs() < EPS);
    assert_eq!(c.keyframes["opacity"].last().unwrap().t, 0.5);
    assert_eq!(
        c.keyframes["opacity"].last().unwrap().value,
        ParamValue::Number(0.75)
    );
}

#[test]
fn move_duplicate_and_remove_clip_with_ripple_and_transitions() {
    let mut spec = empty_spec(
        vec![shot("a", 2.0), shot("b", 3.0)],
        vec![
            track(
                "t1",
                vec![
                    scene_clip("c-a", "a", 0.0, 2.0, 0.0),
                    scene_clip("c-b", "b", 2.0, 3.0, 0.0),
                ],
            ),
            track("t2", vec![image_clip("c-i", 1.0, 2.0)]),
            track("t3", vec![audio_clip("c-aud", 0.0, 2.0)]),
        ],
    );
    set_transition(
        &mut spec,
        "c-a",
        "c-b",
        TransitionKind::Crossfade,
        0.5,
        "linear",
    )
    .unwrap();

    // Overlap rejected with free-from hint.
    let before = spec.clone();
    let err = move_clip(&mut spec, "c-a", 3.0, None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("overlap") && err.contains("c-b") && err.contains("5.00s"));
    assert_eq!(spec, before);

    // Moving onto audio track rejected.
    let err = move_clip(&mut spec, "c-a", 5.0, Some("t3"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("audio-only"));
    assert_eq!(spec, before);

    // Move c-a to t2 after c-i => transition dropped by sanitize.
    move_clip(&mut spec, "c-a", 4.0, Some("t2")).unwrap();
    assert!(spec.transitions.is_empty());

    // Duplicate c-b (no room right after? There IS room at 5.0!).
    let dup_id = duplicate_clip(&mut spec, "c-b").unwrap();
    assert_eq!(find_clip(&spec, &dup_id).start, 5.0);

    // Duplicate c-i when c-a is at 4.0 => right after c-i is 3.0, overlaps [4.0, 6.0], so placed at end 6.0.
    let dup_img = duplicate_clip(&mut spec, "c-i").unwrap();
    assert_eq!(find_clip(&spec, &dup_img).start, 6.0);

    // Removing one copy of shot "b" keeps shot "b" in spec.shots.
    remove_clip(&mut spec, &dup_id, false).unwrap();
    assert!(spec.shots.iter().any(|s| s.id == "b"));

    // Removing last clip of shot "a" removes shot "a" and ripples c-i/dup_img? No, c-i is before c-a.
    // Move c-i after c-a and ripple remove c-a.
    remove_clip(&mut spec, "c-a", true).unwrap();
    assert!(!spec.shots.iter().any(|s| s.id == "a"));
    assert!((find_clip(&spec, &dup_img).start - 4.0).abs() < EPS);
}

#[test]
fn set_clip_validates_kind_specific_properties() {
    let mut spec = empty_spec(
        vec![],
        vec![
            track("t1", vec![text_clip("c-txt", 0.0, 3.0, "Hi")]),
            track("t2", vec![image_clip("c-img", 0.0, 3.0)]),
            track("t3", vec![audio_clip("c-aud", 0.0, 3.0)]),
        ],
    );

    set_clip(
        &mut spec,
        "c-txt",
        ClipPatch {
            name: Some("Banner".to_owned()),
            opacity: Some(0.5),
            text: Some("Welcome".to_owned()),
            text_color: Some("#ff0000".to_owned()),
            ..ClipPatch::default()
        },
    )
    .unwrap();
    let txt = find_clip(&spec, "c-txt");
    assert_eq!(txt.name, "Banner");
    assert_eq!(txt.layout.opacity, 0.5);
    assert_eq!(txt.text.as_ref().unwrap().content, "Welcome");
    assert_eq!(txt.text.as_ref().unwrap().color, "#ff0000");

    // Text patch on image clip => error.
    let err = set_clip(
        &mut spec,
        "c-img",
        ClipPatch {
            text: Some("Nope".to_owned()),
            ..ClipPatch::default()
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("text clips"));

    // Volume/muted on text clip => error.
    let err = set_clip(
        &mut spec,
        "c-txt",
        ClipPatch {
            volume: Some(0.5),
            ..ClipPatch::default()
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("audio and video"));

    // Valid volume/muted on audio clip; out-of-range volume rejected.
    set_clip(
        &mut spec,
        "c-aud",
        ClipPatch {
            volume: Some(1.5),
            muted: Some(true),
            ..ClipPatch::default()
        },
    )
    .unwrap();
    assert_eq!(find_clip(&spec, "c-aud").volume, 1.5);
    assert!(find_clip(&spec, "c-aud").muted);

    let err = set_clip(
        &mut spec,
        "c-aud",
        ClipPatch {
            volume: Some(3.0),
            ..ClipPatch::default()
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains('0') && err.contains('2'));
}

#[test]
fn round_trip_split_then_trim() {
    let mut spec = empty_spec(
        vec![shot("a", 6.0)],
        vec![track("t1", vec![scene_clip("c-a", "a", 0.0, 6.0, 0.0)])],
    );
    let (left, right) = split_clip(&mut spec, "c-a", 3.0).unwrap();
    trim_clip(&mut spec, &left, Edge::End, 2.0).unwrap();
    trim_clip(&mut spec, &right, Edge::Start, 4.0).unwrap();
    assert!((find_clip(&spec, &left).duration - 2.0).abs() < EPS);
    assert!((find_clip(&spec, &right).start - 4.0).abs() < EPS);
    assert!((find_clip(&spec, &right).trim_in - 4.0).abs() < EPS);
    assert!((find_clip(&spec, &right).duration - 2.0).abs() < EPS);
    assert!(crate::timeline_check::timeline_issues(&spec).is_empty());
}

#[test]
fn a_wanted_id_is_used_once_and_must_be_safe() {
    let mut spec = empty_spec(Vec::new(), Vec::new());
    let mut first = new_clip(ClipKind::Text);
    first.id = Some("title".to_owned());
    first.text = Some(TextStyle {
        content: "Hi".to_owned(),
        size: 0.08,
        color: "#ffffff".to_owned(),
        weight: 700,
    });
    assert_eq!(add_clip(&mut spec, first.clone()).unwrap(), "title");
    let again = add_clip(&mut spec, first.clone()).unwrap_err().to_string();
    assert!(again.contains("already used"), "{again}");
    first.id = Some("bad id".to_owned());
    assert!(
        add_clip(&mut spec, first)
            .unwrap_err()
            .to_string()
            .contains("letters, digits")
    );
    assert_eq!(
        add_track_as(&mut spec, Some("music"), Some("Music"), None).unwrap(),
        "music"
    );
    assert!(add_track_as(&mut spec, Some("music"), None, None).is_err());
}
