//! The `video_timeline` tool: an agent builds and edits the timeline without the studio (ADR-0012).

use archa_api::Api;
use serde_json::{Value, json};

fn png(dir: &std::path::Path, name: &str) -> String {
    let path = dir.join(name);
    image::RgbImage::from_pixel(8, 6, image::Rgb([200, 40, 40]))
        .save(&path)
        .unwrap();
    path.to_str().unwrap().to_owned()
}

/// A silent 8 kHz mono WAV of `seconds`.
fn wav(dir: &std::path::Path, name: &str, seconds: u32) -> String {
    let samples = 8000 * seconds;
    let data_len = samples * 2;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&8000_u32.to_le_bytes());
    bytes.extend_from_slice(&16000_u32.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    bytes.extend(std::iter::repeat_n(0_u8, data_len as usize));
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path.to_str().unwrap().to_owned()
}

fn setup() -> (tempfile::TempDir, Api, String) {
    let data = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(data.path()).unwrap();
    let out = api
        .call_tool(
            None,
            "video_create",
            json!({
                "name": "Timeline", "aspect": "9:16",
                "shots": [{ "id": "s1", "duration": 4.0, "camera": { "preset": "orbit" },
                            "code": "function renderAt(t, ctx) { ctx.scene.rotation.y = t; }" }]
            }),
        )
        .unwrap();
    let id = out["id"].as_str().unwrap().to_owned();
    (data, api, id)
}

#[allow(clippy::needless_pass_by_value)] // call sites pass json! literals
fn timeline(api: &Api, id: &str, ops: Value) -> Result<Value, archa_api::ApiError> {
    api.call_tool(None, "video_timeline", json!({ "id": id, "ops": ops }))
}

fn clips(api: &Api, id: &str) -> Vec<Value> {
    let got = api
        .call_tool(None, "video_get", json!({ "id": id }))
        .unwrap();
    got["timeline"]["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|t| t["clips"].as_array().unwrap().clone())
        .collect()
}

#[test]
fn builds_a_nine_by_sixteen_video_with_title_photo_and_effects() {
    let (_data, api, id) = setup();
    let src = tempfile::tempdir().unwrap();
    let photo = api
        .call_tool(
            None,
            "asset_add",
            json!({ "path": png(src.path(), "photo.png") }),
        )
        .unwrap();
    let path = photo["path"].as_str().unwrap();
    let out = timeline(
        &api,
        &id,
        json!([
            { "op": "addTrack", "id": "photos", "name": "Photos" },
            { "op": "addClip", "id": "photo", "asset": path, "trackId": "photos", "start": 0, "duration": 3 },
            { "op": "addEffect", "clipId": "photo", "kind": "kenBurns", "params": { "scaleTo": 1.4 } },
            { "op": "addTrack", "id": "titles" },
            { "op": "addClip", "id": "title", "trackId": "titles", "start": 0.5, "duration": 2,
              "text": { "content": "Hello", "size": 0.1 } },
            { "op": "addEffect", "clipId": "title", "kind": "textIn", "variant": "slideUp" },
            { "op": "addKeyframe", "clipId": "title", "property": "opacity", "t": 0, "value": 0 },
            { "op": "addKeyframe", "clipId": "title", "property": "opacity", "t": 1, "value": 1, "easing": "easeOut" }
        ]),
    )
    .unwrap();
    assert_eq!(out["applied"], 8);
    assert_eq!(out["results"][1]["clipId"], "photo");
    let all = clips(&api, &id);
    let title = all.iter().find(|c| c["id"] == "title").unwrap();
    assert_eq!(title["keyframes"][0]["property"], "opacity");
    assert_eq!(title["effects"][0]["kind"], "textIn");
    let photo_clip = all.iter().find(|c| c["id"] == "photo").unwrap();
    assert_eq!(photo_clip["asset"], path);
}

#[test]
fn split_trim_move_duplicate_and_remove_work_through_the_tool() {
    let (_data, api, id) = setup();
    let out = timeline(
        &api,
        &id,
        json!([
            { "op": "splitClip", "clipId": "nope", "at": 2 },
        ]),
    );
    // The scene clip id is generated; read it first.
    assert!(out.is_err(), "unknown clip id must be an error");
    let first = clips(&api, &id)[0]["id"].as_str().unwrap().to_owned();
    let split = timeline(
        &api,
        &id,
        json!([{ "op": "splitClip", "clipId": first, "at": 2 }]),
    )
    .unwrap();
    let right = split["results"][0]["rightId"].as_str().unwrap().to_owned();
    assert_eq!(clips(&api, &id).len(), 2);
    timeline(
        &api,
        &id,
        json!([
            { "op": "trimClip", "clipId": right, "edge": "end", "to": 3 },
            { "op": "duplicateClip", "clipId": first },
            { "op": "removeClip", "clipId": right, "ripple": false },
        ]),
    )
    .unwrap();
    assert_eq!(clips(&api, &id).len(), 2);
}

#[test]
fn removing_the_last_scene_clip_drops_the_scene_code() {
    let (_data, api, id) = setup();
    api.call_tool(
        None,
        "video_update",
        json!({ "id": id, "shots": [{ "id": "s2", "duration": 2.0, "camera": { "preset": "orbit" },
                "code": "function renderAt(t, ctx) {}" }] }),
    )
    .unwrap();
    let second = clips(&api, &id)[1]["id"].as_str().unwrap().to_owned();
    timeline(&api, &id, json!([{ "op": "removeClip", "clipId": second }])).unwrap();
    let got = api
        .call_tool(None, "video_get", json!({ "id": id }))
        .unwrap();
    assert_eq!(got["scenes"].as_object().unwrap().len(), 1, "{got}");
    assert_eq!(got["spec"]["shots"].as_array().unwrap().len(), 1);
    // The only shot cannot go: a video needs one.
    let first = clips(&api, &id)[0]["id"].as_str().unwrap().to_owned();
    let err = timeline(&api, &id, json!([{ "op": "removeClip", "clipId": first }]))
        .unwrap_err()
        .to_string();
    assert!(err.contains("1 to 24 shots"), "{err}");
}

#[test]
fn mistakes_name_the_step_and_change_nothing() {
    let (_data, api, id) = setup();
    let before = api
        .call_tool(None, "video_get", json!({ "id": id }))
        .unwrap()["spec"]
        .clone();
    let overlap = timeline(
        &api,
        &id,
        json!([
            { "op": "addTrack", "id": "t9" },
            { "op": "addClip", "id": "a", "trackId": "t9", "start": 0, "duration": 2, "text": { "content": "A" } },
            { "op": "addClip", "id": "b", "trackId": "t9", "start": 1, "duration": 2, "text": { "content": "B" } },
        ]),
    )
    .unwrap_err()
    .to_string();
    assert!(
        overlap.contains("step 3 (addClip)") && overlap.contains("overlap"),
        "{overlap}"
    );
    let unknown = timeline(&api, &id, json!([{ "op": "addClip", "foo": 1 }]))
        .unwrap_err()
        .to_string();
    assert!(
        unknown.contains("step 1 (addClip)") && unknown.contains("foo"),
        "{unknown}"
    );
    let bad_op = timeline(&api, &id, json!([{ "op": "explode" }]))
        .unwrap_err()
        .to_string();
    assert!(bad_op.contains("explode"), "{bad_op}");
    let missing = timeline(
        &api,
        &id,
        json!([{ "op": "addClip", "asset": "images/none.png" }]),
    )
    .unwrap_err()
    .to_string();
    assert!(
        missing.contains("not in the library") && missing.contains("asset_add"),
        "{missing}"
    );
    let after = api
        .call_tool(None, "video_get", json!({ "id": id }))
        .unwrap()["spec"]
        .clone();
    assert_eq!(before, after, "a failed call must not change the project");
}

#[test]
fn audio_clips_get_a_track_volume_keyframes_and_fades() {
    let (_data, api, id) = setup();
    if archa_video::encode::locate_ffmpeg(std::path::Path::new("__none__")).is_err() {
        eprintln!("skipping: the audio length is read with FFmpeg");
        return;
    }
    let src = tempfile::tempdir().unwrap();
    let song = api
        .call_tool(
            None,
            "asset_add",
            json!({ "path": wav(src.path(), "song.wav", 6) }),
        )
        .unwrap();
    let path = song["path"].as_str().unwrap();
    assert!(path.starts_with("audio/"), "{path}");
    let out = timeline(
        &api,
        &id,
        json!([
            { "op": "addClip", "id": "music", "asset": path, "start": 0, "duration": 4, "trimIn": 1, "volume": 0.6 },
            { "op": "addEffect", "clipId": "music", "kind": "fadeIn", "params": { "duration": 1 } },
            { "op": "addEffect", "clipId": "music", "kind": "fadeOut", "params": { "duration": 1.5 } },
            { "op": "addKeyframe", "clipId": "music", "property": "volume", "t": 0, "value": 0.2 },
            { "op": "addKeyframe", "clipId": "music", "property": "volume", "t": 3, "value": 1 },
            { "op": "setClip", "clipId": "music", "muted": false },
        ]),
    )
    .unwrap();
    assert_eq!(out["applied"], 6);
    let music = clips(&api, &id)
        .into_iter()
        .find(|c| c["id"] == "music")
        .unwrap();
    assert_eq!(music["kind"], "audio");
    assert_eq!(music["volume"], 0.6);
    // Too long for the source (6 s file, 1 s trim) is refused with the reason.
    let too_long = timeline(
        &api,
        &id,
        json!([{ "op": "trimClip", "clipId": "music", "edge": "end", "to": 7 }]),
    )
    .unwrap_err()
    .to_string();
    assert!(too_long.contains("step 1 (trimClip)"), "{too_long}");
    // Volume does not exist on a text clip.
    let wrong = timeline(
        &api,
        &id,
        json!([
            { "op": "addClip", "id": "t1", "text": { "content": "x" }, "start": 0, "duration": 1 },
            { "op": "setClip", "clipId": "t1", "volume": 0.5 },
        ]),
    )
    .unwrap_err()
    .to_string();
    assert!(wrong.contains("volume"), "{wrong}");
}

#[test]
fn transitions_and_the_catalogue() {
    let (_data, api, id) = setup();
    let first = clips(&api, &id)[0]["id"].as_str().unwrap().to_owned();
    let split = timeline(
        &api,
        &id,
        json!([{ "op": "splitClip", "clipId": first, "at": 2 }]),
    )
    .unwrap();
    let right = split["results"][0]["rightId"].as_str().unwrap().to_owned();
    let out = timeline(
        &api,
        &id,
        json!([{ "op": "setTransition", "from": first, "to": right, "kind": "crossfade", "duration": 0.6 }]),
    )
    .unwrap();
    assert_eq!(out["timeline"]["transitions"][0]["kind"], "crossfade");
    timeline(
        &api,
        &id,
        json!([{ "op": "removeTransition", "from": first, "to": right }]),
    )
    .unwrap();
    let cat = api.call_tool(None, "video_catalogue", json!({})).unwrap();
    assert!(
        cat["effects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "kenBurns")
    );
    assert!(
        cat["keyframeProperties"]["audio"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p == "volume")
    );
}

#[test]
fn concurrent_timeline_calls_keep_every_edit() {
    let (_data, api, id) = setup();
    let api = std::sync::Arc::new(api);
    let workers: Vec<_> = (0..8)
        .map(|n| {
            let (api, id) = (api.clone(), id.clone());
            std::thread::spawn(move || {
                timeline(
                    &api,
                    &id,
                    json!([{ "op": "addTrack", "id": format!("w{n}") },
                           { "op": "addClip", "id": format!("c{n}"), "trackId": format!("w{n}"), "start": 0, "duration": 1,
                             "text": { "content": format!("T{n}") } }]),
                )
                .unwrap();
            })
        })
        .collect();
    for w in workers {
        w.join().unwrap();
    }
    let all = clips(&api, &id);
    let texts = (0..8)
        .filter(|n| all.iter().any(|c| c["id"] == format!("c{n}")))
        .count();
    assert_eq!(texts, 8, "an edit of a concurrent call was lost");
}
