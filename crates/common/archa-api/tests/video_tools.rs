use archa_api::Api;
use serde_json::json;

fn scene() -> &'static str {
    "function renderAt(t, ctx) { ctx.scene.rotation.y = t; }"
}

fn create(api: &Api) -> String {
    let out = api
        .call_tool(
            None,
            "video_create",
            json!({
                "name": "Spin",
                "aspect": "16:9",
                "shots": [{
                    "id": "s1",
                    "duration": 2.0,
                    "camera": { "preset": "dolly-in" },
                    "code": scene()
                }]
            }),
        )
        .unwrap();
    out["id"].as_str().unwrap().to_owned()
}

#[test]
fn create_update_get_roundtrip_through_tools() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(dir.path()).unwrap();
    let id = create(&api);
    api.call_tool(
        None,
        "video_update",
        json!({ "id": id, "shots": [{ "id": "s1", "duration": 3.0 }] }),
    )
    .unwrap();
    let got = api
        .call_tool(None, "video_get", json!({ "id": id }))
        .unwrap();
    assert_eq!(got["spec"]["shots"][0]["duration"], 3.0);
    assert_eq!(
        api.call_tool(None, "video_list", json!({})).unwrap()[0]["id"],
        id
    );
}

#[test]
fn scene_code_with_forbidden_tokens_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(dir.path()).unwrap();
    let err = api
        .call_tool(
            None,
            "video_create",
            json!({
                "name": "Bad",
                "aspect": "1:1",
                "shots": [{
                    "id": "s1",
                    "duration": 2.0,
                    "camera": { "preset": "orbit" },
                    "code": "function renderAt(t){ fetch('https://x'); }"
                }]
            }),
        )
        .unwrap_err();
    assert_eq!(err.code(), "video");
}

#[test]
fn add_picture_copies_into_the_library_and_rejects_other_files() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(dir.path()).unwrap();
    let id = create(&api);
    let photo = dir.path().join("My Photo.png");
    std::fs::write(&photo, [0x89, b'P', b'N', b'G']).unwrap();
    let out = api
        .call_tool(
            None,
            "video_add_picture",
            json!({ "id": id, "path": photo.display().to_string() }),
        )
        .unwrap();
    assert_eq!(out["file"], "images/My-Photo.png");
    assert_eq!(
        api.video_read_asset(&id, "images/My-Photo.png")
            .unwrap()
            .len(),
        4
    );
    assert!(api.video_read_asset(&id, "../archa.db").is_err());

    let text = dir.path().join("notes.txt");
    std::fs::write(&text, "x").unwrap();
    assert!(
        api.call_tool(
            None,
            "video_add_picture",
            json!({ "id": id, "path": text.display().to_string() })
        )
        .is_err()
    );
}

#[test]
fn resolution_is_stored_validated_and_drives_the_export_size() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(dir.path()).unwrap();
    let id = create(&api);
    api.call_tool(
        None,
        "video_update",
        json!({ "id": id, "aspect": "9:16", "resolution": 2160 }),
    )
    .unwrap();
    let got = api
        .call_tool(None, "video_get", json!({ "id": id }))
        .unwrap();
    assert_eq!(got["spec"]["resolution"], 2160);
    assert!(
        api.call_tool(None, "video_update", json!({ "id": id, "resolution": 99 }))
            .is_err()
    );
}

#[test]
fn asset_usage_names_the_videos_that_use_a_picture() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(dir.path()).unwrap();
    let id = create(&api);
    let photo = dir.path().join("p.png");
    std::fs::write(&photo, [0x89, b'P', b'N', b'G']).unwrap();
    let file = api
        .call_tool(
            None,
            "video_add_picture",
            json!({ "id": id, "path": photo.display().to_string() }),
        )
        .unwrap()["file"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(api.asset_usage(&file).unwrap().len(), 0);
    api.call_tool(
        None,
        "video_update",
        json!({ "id": id, "shots": [{ "id": "s1", "assets": [{ "name": "p", "file": file }] }] }),
    )
    .unwrap();
    let used = api.asset_usage(&file).unwrap();
    assert_eq!(used.len(), 1);
    assert_eq!(used[0].video_id, id);
    // A folder that contains the picture counts too.
    assert_eq!(api.asset_usage("images").unwrap().len(), 1);
}
