use archa_api::Api;
use serde_json::json;

fn png(dir: &std::path::Path, name: &str, shade: u8) -> std::path::PathBuf {
    let path = dir.join(name);
    image::RgbImage::from_pixel(4, 3, image::Rgb([shade, 0, 0]))
        .save(&path)
        .unwrap();
    path
}

#[test]
fn add_list_search_and_dedupe_through_the_tools() {
    let data = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(data.path()).unwrap();
    let src = tempfile::tempdir().unwrap();
    let a = png(src.path(), "Logo One.png", 10);
    let entry = api
        .call_tool(None, "asset_add", json!({ "path": a.to_str().unwrap() }))
        .unwrap();
    assert_eq!(entry["kind"], "image");
    assert!(entry["path"].as_str().unwrap().starts_with("images/"));
    assert_eq!(entry["width"], 4);
    // Same content under another name is stored once.
    let b = png(src.path(), "copy.png", 10);
    let again = api
        .call_tool(None, "asset_add", json!({ "path": b.to_str().unwrap() }))
        .unwrap();
    assert_eq!(again["path"], entry["path"]);
    let listed = api
        .call_tool(None, "asset_list", json!({ "kind": "image" }))
        .unwrap();
    assert_eq!(listed["count"], 1);
    let found = api
        .call_tool(None, "asset_list", json!({ "query": "logo" }))
        .unwrap();
    assert_eq!(found["count"], 1);
    assert!(
        api.call_tool(None, "asset_list", json!({ "kind": "nonsense" }))
            .is_err()
    );
}

#[test]
fn downloads_refuse_private_addresses() {
    let data = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(data.path()).unwrap();
    for url in [
        "http://127.0.0.1/x.png",
        "http://localhost/x.png",
        "file:///etc/passwd",
    ] {
        assert!(
            api.call_tool(None, "asset_download", json!({ "url": url }))
                .is_err(),
            "{url} must be refused"
        );
    }
}

#[test]
fn old_exports_move_into_the_library_on_open() {
    let data = tempfile::tempdir().unwrap();
    let old = data.path().join("exports").join("video");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("clip.mp4"), b"not really a video").unwrap();
    let api = Api::open_in_dir(data.path()).unwrap();
    let listed = api
        .call_tool(None, "asset_list", json!({ "folder": "generated/video" }))
        .unwrap();
    assert_eq!(listed["count"], 1);
    assert_eq!(listed["assets"][0]["origin"], "exported");
    assert!(!old.join("clip.mp4").exists());
}

#[test]
fn paths_outside_the_library_are_refused() {
    let data = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(data.path()).unwrap();
    assert!(api.asset_abs_path("../archa.db").is_err());
    assert!(api.asset_delete("../archa.db").is_err());
    assert!(api.asset_mkdir("C:/evil").is_err());
}

/// Regression: an https URL used to panic ("provider is Rustls but feature is not enabled") before any request was made.
#[test]
fn https_downloads_do_not_panic_even_when_offline() {
    let data = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(data.path()).unwrap();
    let result = api.call_tool(
        None,
        "asset_download",
        json!({ "url": "https://archa-invalid.invalid/x.png" }),
    );
    assert!(result.is_err());
}
