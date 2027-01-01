//! Renaming or moving a library file (or its folder) keeps the video projects that use it pointing at it.

use archa_api::Api;
use serde_json::{Value, json};

fn png(dir: &std::path::Path, name: &str) -> String {
    let path = dir.join(name);
    // Colour from the name, so two files never dedupe into one library entry.
    image::RgbImage::from_pixel(8, 6, image::Rgb([name.as_bytes()[0], 40, 40]))
        .save(&path)
        .unwrap();
    path.to_str().unwrap().to_owned()
}

/// A project whose timeline has one clip showing a library photo; returns (video id, library path).
fn video_with_photo(api: &Api, src: &std::path::Path) -> (String, String) {
    let out = api
        .call_tool(
            None,
            "video_create",
            json!({
                "name": "Relink", "aspect": "16:9",
                "shots": [{ "id": "s1", "duration": 2.0, "camera": { "preset": "orbit" },
                            "code": "function renderAt(t, ctx) { ctx.scene.rotation.y = t; }" }]
            }),
        )
        .unwrap();
    let id = out["id"].as_str().unwrap().to_owned();
    let photo = api
        .call_tool(None, "asset_add", json!({ "path": png(src, "photo.png") }))
        .unwrap();
    let path = photo["path"].as_str().unwrap().to_owned();
    api.call_tool(
        None,
        "video_timeline",
        json!({ "id": id, "ops": [
            { "op": "addTrack", "id": "photos" },
            { "op": "addClip", "id": "photo", "asset": path, "trackId": "photos", "start": 0, "duration": 2 }
        ]}),
    )
    .unwrap();
    (id, path)
}

fn clip_asset(api: &Api, id: &str) -> Value {
    let project = api.video_get(id).unwrap();
    let clip = project
        .spec
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .find(|c| c.id == "photo")
        .unwrap();
    json!(clip.asset_path)
}

#[test]
fn renaming_a_used_file_updates_the_clip() {
    let data = tempfile::tempdir().unwrap();
    let src = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(data.path()).unwrap();
    let (id, path) = video_with_photo(&api, src.path());

    let moved = api.asset_rename(&path, "cover.png").unwrap();

    assert!(moved.path.ends_with("cover.png"), "{}", moved.path);
    assert_eq!(moved.videos, vec![id.clone()]);
    assert_eq!(clip_asset(&api, &id), json!(moved.path));
    assert_eq!(api.asset_usage(&moved.path).unwrap().len(), 1);
}

#[test]
fn moving_the_folder_of_a_used_file_updates_the_clip() {
    let data = tempfile::tempdir().unwrap();
    let src = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(data.path()).unwrap();
    let (id, path) = video_with_photo(&api, src.path());
    api.asset_mkdir("brand").unwrap();

    let moved = api.asset_move(&path, "brand").unwrap();

    assert!(moved.path.starts_with("brand/"), "{}", moved.path);
    assert_eq!(moved.videos, vec![id.clone()]);
    assert_eq!(clip_asset(&api, &id), json!(moved.path));

    let renamed = api.asset_rename("brand", "identity").unwrap();
    assert_eq!(renamed.videos, vec![id.clone()]);
    assert_eq!(
        clip_asset(&api, &id),
        json!(moved.path.replacen("brand/", "identity/", 1))
    );
}

#[test]
fn an_unused_file_touches_no_project() {
    let data = tempfile::tempdir().unwrap();
    let src = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(data.path()).unwrap();
    let (id, path) = video_with_photo(&api, src.path());
    let other = api
        .call_tool(
            None,
            "asset_add",
            json!({ "path": png(src.path(), "other.png") }),
        )
        .unwrap();

    let moved = api
        .asset_rename(other["path"].as_str().unwrap(), "x.png")
        .unwrap();

    assert_eq!(moved.videos, Vec::<String>::new());
    assert_eq!(clip_asset(&api, &id), json!(path));
}
