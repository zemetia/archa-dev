//! Parity test runner for `data/animate-fixtures.json` (shared with TypeScript tests).

use archa_video::animate::{add_effect, add_keyframe, remove_keyframe};
use archa_video::animation::EffectKind;
use archa_video::timeline::{Clip, Track};
use archa_video::{Aspect, ParamValue, SPEC_VERSION, VideoSpec, VideoStyle};
use serde::Deserialize;

const FIXTURES_JSON: &str = include_str!("../data/animate-fixtures.json");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fixture {
    name: String,
    clip: Clip,
    op: String,
    args: serde_json::Value,
    expected: Option<Clip>,
    expected_error: Option<String>,
}

fn wrap(clip: Clip) -> VideoSpec {
    VideoSpec {
        id: "fx-test".to_owned(),
        name: "Fixtures".to_owned(),
        prompt: String::new(),
        aspect: Aspect {
            width: 16,
            height: 9,
        },
        resolution: 1080,
        fps: 30,
        style: VideoStyle::ThreeD,
        shots: Vec::new(),
        version: SPEC_VERSION,
        tracks: vec![Track {
            id: "t1".to_owned(),
            name: "Track".to_owned(),
            hidden: false,
            clips: vec![clip],
        }],
        transitions: Vec::new(),
        poster: None,
    }
}

#[test]
fn animate_fixtures_match_expected_outputs() {
    let fixtures: Vec<Fixture> =
        serde_json::from_str(FIXTURES_JSON).expect("animate-fixtures.json is valid");
    assert!(!fixtures.is_empty());

    for fx in fixtures {
        let clip_id = fx.clip.id.clone();
        let mut spec = wrap(fx.clip);
        let result = match fx.op.as_str() {
            "add_keyframe" => {
                let property = fx.args["property"].as_str().unwrap();
                let t = fx.args["t"].as_f64().unwrap();
                let value: ParamValue = serde_json::from_value(fx.args["value"].clone()).unwrap();
                let easing = fx.args["easing"].as_str().unwrap();
                add_keyframe(&mut spec, &clip_id, property, t, value, easing)
            }
            "remove_keyframe" => {
                let property = fx.args["property"].as_str().unwrap();
                let t = fx.args["t"].as_f64().unwrap();
                remove_keyframe(&mut spec, &clip_id, property, t)
            }
            "add_effect" => {
                let kind: EffectKind = serde_json::from_value(fx.args["kind"].clone()).unwrap();
                add_effect(&mut spec, &clip_id, kind).map(|_| ())
            }
            other => panic!("fixture {}: unknown op {other}", fx.name),
        };

        if let Some(needle) = fx.expected_error {
            let err = result.unwrap_err().to_string();
            assert!(
                err.contains(&needle),
                "fixture {}: error '{err}' did not contain '{needle}'",
                fx.name
            );
        } else {
            result.unwrap_or_else(|e| panic!("fixture {} failed unexpectedly: {e}", fx.name));
            let expected = fx.expected.expect("expected clip must be present");
            assert_eq!(spec.tracks[0].clips[0], expected, "fixture {}", fx.name);
        }
    }
}
