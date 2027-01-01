use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use archa_api::{Api, AssetFilter, AssetOrigin, AssetSort};
use archa_video::{AssetRef, Clip, ClipKind, ClipLayout};
use serde_json::json;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

type Entries<'a> = &'a [(&'a str, &'a [u8])];

fn scene_code() -> &'static str {
    "function renderAt(t, ctx) { ctx.scene.rotation.y = t; }"
}

fn create_project(api: &Api, name: &str) -> String {
    let out = api
        .call_tool(
            None,
            "video_create",
            json!({
                "name": name,
                "aspect": "16:9",
                "shots": [{
                    "id": "s1",
                    "duration": 2.0,
                    "camera": { "preset": "dolly-in" },
                    "code": scene_code()
                }]
            }),
        )
        .unwrap();
    out["id"].as_str().unwrap().to_owned()
}

fn add_png(api: &Api, dir: &Path, name: &str, bytes: &[u8]) -> String {
    let file = dir.join(name);
    fs::write(&file, bytes).unwrap();
    api.call_tool(
        None,
        "asset_add",
        json!({ "path": file.display().to_string(), "folder": "images" }),
    )
    .unwrap()["path"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let file = File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in entries {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn round_trip_exports_and_imports_into_fresh_api() {
    let src_dir = tempfile::tempdir().unwrap();
    let dst_dir = tempfile::tempdir().unwrap();
    let out_dir = tempfile::tempdir().unwrap();
    let api1 = Api::open_in_dir(src_dir.path()).unwrap();
    let id = create_project(&api1, "Demo");
    let png_bytes = b"\x89PNG\r\n\x1a\nroundtrip-data";
    let asset_path = add_png(&api1, src_dir.path(), "photo.png", png_bytes);

    let mut project = api1.video_get(&id).unwrap();
    project.spec.shots[0].assets.push(AssetRef {
        name: "photo".to_owned(),
        file: asset_path.clone(),
        depth: Some(0.5),
    });
    project.spec.tracks[0].clips.push(Clip {
        id: "c-img".to_owned(),
        kind: ClipKind::Image,
        name: "photo".to_owned(),
        start: 2.0,
        duration: 1.0,
        trim_in: 0.0,
        shot_id: None,
        source_duration: None,
        asset_path: Some(asset_path.clone()),
        text: None,
        layout: ClipLayout::default(),
        keyframes: std::collections::BTreeMap::new(),
        effects: Vec::new(),
        volume: 1.0,
        muted: false,
    });
    api1.video_save(&project).unwrap();

    let bundle_path = out_dir.path().join("demo");
    let summary = api1.video_export_bundle(&id, &bundle_path).unwrap();
    assert!(summary.path.ends_with(".archavideo"));
    assert_eq!(summary.assets, 1);
    assert_eq!(summary.missing.len(), 0);
    assert!(summary.bytes > 0);

    let api2 = Api::open_in_dir(dst_dir.path()).unwrap();
    let imported = api2.video_import_bundle(Path::new(&summary.path)).unwrap();
    assert_ne!(imported.spec.id, project.spec.id);
    assert_eq!(imported.spec.name, project.spec.name);
    assert_eq!(imported.scenes, project.scenes);

    let mut expected_spec = project.spec.clone();
    expected_spec.id = imported.spec.id.clone();
    assert_eq!(imported.spec, expected_spec);

    let loaded = api2.video_get(&imported.spec.id).unwrap();
    assert_eq!(loaded, imported);
    let read_back = api2.asset_read(&asset_path, 1024 * 1024).unwrap();
    assert_eq!(read_back, png_bytes);
}

#[test]
fn missing_asset_is_reported_and_bundle_still_imports() {
    let src_dir = tempfile::tempdir().unwrap();
    let dst_dir = tempfile::tempdir().unwrap();
    let out_dir = tempfile::tempdir().unwrap();
    let api1 = Api::open_in_dir(src_dir.path()).unwrap();
    let id = create_project(&api1, "WithMissing");

    let mut project = api1.video_get(&id).unwrap();
    project.spec.shots[0].assets.push(AssetRef {
        name: "gone".to_owned(),
        file: "images/missing.png".to_owned(),
        depth: None,
    });
    api1.video_save(&project).unwrap();

    let bundle_path = out_dir.path().join("missing.archavideo");
    let summary = api1.video_export_bundle(&id, &bundle_path).unwrap();
    assert_eq!(summary.assets, 0);
    assert_eq!(summary.missing, vec!["images/missing.png".to_owned()]);

    let api2 = Api::open_in_dir(dst_dir.path()).unwrap();
    let imported = api2.video_import_bundle(&bundle_path).unwrap();
    assert_eq!(imported.spec.shots[0].assets[0].file, "images/missing.png");
}

#[test]
fn import_rejects_bad_and_unsafe_bundles_leaving_library_empty() {
    let dst_dir = tempfile::tempdir().unwrap();
    let zip_dir = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(dst_dir.path()).unwrap();

    let valid_manifest =
        br#"{"format":"archavideo","version":1,"name":"X","exportedAt":1,"assets":0}"#;
    let bad_format = br#"{"format":"other","version":1,"name":"X","exportedAt":1,"assets":0}"#;
    let future_ver = br#"{"format":"archavideo","version":2,"name":"X","exportedAt":1,"assets":0}"#;

    let cases: [(&str, Entries); 5] = [
        (
            "traversal.archavideo",
            &[
                ("manifest.json", valid_manifest),
                ("assets/../evil.png", b"x"),
            ],
        ),
        (
            "backslash.archavideo",
            &[
                ("manifest.json", valid_manifest),
                ("assets\\evil.png", b"x"),
            ],
        ),
        ("no_manifest.archavideo", &[("project.json", b"{}")]),
        (
            "bad_format.archavideo",
            &[("manifest.json", bad_format), ("project.json", b"{}")],
        ),
        (
            "future_version.archavideo",
            &[("manifest.json", future_ver), ("project.json", b"{}")],
        ),
    ];

    for (name, entries) in cases {
        let p = zip_dir.path().join(name);
        write_zip(&p, entries);
        let err = api.video_import_bundle(&p).unwrap_err();
        assert!(!err.to_string().is_empty(), "{name} should return an error");
    }

    let all_assets = api
        .asset_list("", true, &AssetFilter::default(), AssetSort::default())
        .unwrap();
    assert_eq!(all_assets.len(), 0);
    assert_eq!(api.video_list().unwrap().len(), 0);
}

#[test]
fn name_collision_remaps_asset_path_to_bundle_bytes() {
    let src_dir = tempfile::tempdir().unwrap();
    let dst_dir = tempfile::tempdir().unwrap();
    let out_dir = tempfile::tempdir().unwrap();

    let api1 = Api::open_in_dir(src_dir.path()).unwrap();
    let id = create_project(&api1, "Collide");
    let bundle_bytes = b"\x89PNG\r\n\x1a\nbundle-version";
    let asset_path = add_png(&api1, src_dir.path(), "photo.png", bundle_bytes);
    let mut project = api1.video_get(&id).unwrap();
    project.spec.shots[0].assets.push(AssetRef {
        name: "photo".to_owned(),
        file: asset_path.clone(),
        depth: None,
    });
    api1.video_save(&project).unwrap();

    let bundle_path = out_dir.path().join("collide.archavideo");
    api1.video_export_bundle(&id, &bundle_path).unwrap();

    let api2 = Api::open_in_dir(dst_dir.path()).unwrap();
    let existing_file = dst_dir.path().join("photo.png");
    let existing_bytes = b"\x89PNG\r\n\x1a\nexisting-other";
    fs::write(&existing_file, existing_bytes).unwrap();
    let existing_entry = api2
        .asset_import(
            &existing_file,
            Some("images"),
            Some("photo.png"),
            AssetOrigin::Imported,
        )
        .unwrap();
    assert_eq!(existing_entry.path, "images/photo.png");

    let imported = api2.video_import_bundle(&bundle_path).unwrap();
    let remapped = &imported.spec.shots[0].assets[0].file;
    assert_ne!(remapped, "images/photo.png");
    assert_eq!(
        api2.asset_read(remapped, 1024 * 1024).unwrap(),
        bundle_bytes
    );
    assert_eq!(
        api2.asset_read("images/photo.png", 1024 * 1024).unwrap(),
        existing_bytes
    );
}

#[test]
fn exporting_twice_to_same_path_is_atomic_and_leaves_no_tmp_file() {
    let src_dir = tempfile::tempdir().unwrap();
    let out_dir = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(src_dir.path()).unwrap();
    let id = create_project(&api, "Twice");
    let target = out_dir.path().join("same.archavideo");

    let first = api.video_export_bundle(&id, &target).unwrap();
    let second = api.video_export_bundle(&id, &target).unwrap();
    assert_eq!(first.path, second.path);
    assert!(second.bytes > 0);

    let names: Vec<String> = fs::read_dir(out_dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["same.archavideo".to_owned()]);

    let dst_dir = tempfile::tempdir().unwrap();
    let api2 = Api::open_in_dir(dst_dir.path()).unwrap();
    let imported = api2.video_import_bundle(&target).unwrap();
    assert_eq!(imported.spec.name, "Twice");
}
