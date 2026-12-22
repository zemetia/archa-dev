use std::io::Write as _;
use std::path::{Path, PathBuf};

use archa_models::Document;
use archa_storage::{StorageError, legacy::electron};
use serde_json::json;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("legacy")
}

fn build_archa_zip(
    manifest: &serde_json::Value,
    document: &serde_json::Value,
    pages: &[(&str, &serde_json::Value)],
) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(serde_json::to_string_pretty(manifest).unwrap().as_bytes())
            .unwrap();
        zip.start_file("document.json", opts).unwrap();
        zip.write_all(serde_json::to_string_pretty(document).unwrap().as_bytes())
            .unwrap();
        for (entry, content) in pages {
            zip.start_file(*entry, opts).unwrap();
            zip.write_all(serde_json::to_string_pretty(content).unwrap().as_bytes())
                .unwrap();
        }
        zip.finish().unwrap();
    }
    buf.into_inner()
}

#[test]
fn all_legacy_fixtures_round_trip_with_expected_parity() {
    let cases = [
        ("all-nodes", 5, false),
        ("deck", 5, false),
        ("legacy-v1", 1, true),
        ("legacy-v4-dataurl", 4, true),
        ("minimal-empty", 5, false),
    ];

    for (name, expected_version, expected_migrated) in cases {
        let dir = fixtures_dir();
        let archa_path = dir.join(format!("{name}.archa"));
        let expected_path = dir.join(format!("{name}.expected.json"));

        let original_bytes = std::fs::read(&archa_path).unwrap();
        let opened = electron::open(&archa_path).unwrap();
        let after_bytes = std::fs::read(&archa_path).unwrap();
        assert_eq!(
            original_bytes, after_bytes,
            "{name}: open must be strictly read-only"
        );

        assert_eq!(
            opened.report.file_version, expected_version,
            "{name}: version"
        );
        assert_eq!(
            opened.report.migrated, expected_migrated,
            "{name}: migrated"
        );
        assert!(
            opened.report.unknown_fields.is_empty(),
            "{name}: unexpected unknown fields: {:?}",
            opened.report.unknown_fields
        );
        assert!(
            opened.report.warnings.is_empty(),
            "{name}: unexpected warnings: {:?}",
            opened.report.warnings
        );
        opened.document.validate().unwrap();

        let expected_raw = std::fs::read_to_string(&expected_path).unwrap();
        let expected_doc: Document = serde_json::from_str(&expected_raw).unwrap();
        assert_eq!(
            opened.document, expected_doc,
            "{name}: model parity mismatch"
        );

        let peek = electron::peek_file(&archa_path).unwrap().0;
        assert_eq!(peek.id, *expected_doc.id());
        assert_eq!(peek.name, expected_doc.name());
        assert_eq!(peek.pages, expected_doc.pages.len());
        assert_eq!(peek.format_version, expected_version);
    }
}

#[test]
fn reads_external_assets_and_legacy_asset_folder_and_rejects_traversal() {
    let all_nodes = fixtures_dir().join("all-nodes.archa");
    let bytes = electron::read_asset(&all_nodes, "asset:images/hero.png").unwrap();
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

    for bad in [
        "https://example.com/a.png",
        "asset:../secret.png",
        "asset:images/../../secret.png",
        "asset:/abs.png",
        r"asset:images\hero.png",
        "asset:C:hero.png",
    ] {
        assert!(
            matches!(
                electron::read_asset(&all_nodes, bad),
                Err(StorageError::AssetNotFound(_))
            ),
            "expected AssetNotFound for {bad}"
        );
    }

    // Legacy pre-1.7.3 `<stem>-asset/` fallback (images at root of folder).
    let tmp = tempfile::tempdir().unwrap();
    let archa = tmp.path().join("old.archa");
    std::fs::write(&archa, b"").unwrap();
    let legacy_dir = tmp.path().join("old-asset");
    std::fs::create_dir_all(&legacy_dir).unwrap();
    std::fs::write(legacy_dir.join("banner.png"), b"png-bytes").unwrap();
    assert_eq!(
        electron::read_asset(&archa, "asset:images/banner.png").unwrap(),
        b"png-bytes"
    );
}

#[test]
fn unknown_fields_are_reported_not_silently_dropped() {
    let manifest = json!({
        "format": "archa",
        "formatVersion": 5,
        "id": "doc0unk001",
        "name": "Unknown Props",
        "createdWith": "archadev",
        "pages": [{ "id": "pg01", "name": "Page 1", "rootId": "nd01", "entry": "pages/pg01.json" }]
    });
    let document = json!({
        "meta": { "id": "doc0unk001", "name": "Unknown Props", "formatVersion": 5, "createdWith": "archadev" },
        "variables": [{ "id": "v1", "type": "number", "name": "gap", "value": 8, "futureVarProp": true }],
        "comments": [{
            "id": "c1",
            "x": 0,
            "y": 0,
            "futureCommentProp": "hi",
            "messages": [{ "id": "m1", "author": "A", "text": "ok", "ts": 1 }]
        }]
    });
    let page = json!({
        "rootId": "nd01",
        "nodes": {
            "nd01": { "id": "nd01", "type": "page", "name": "Page 1", "parentId": null, "children": [], "futureProp": 42 }
        }
    });

    let zip_bytes = build_archa_zip(&manifest, &document, &[("pages/pg01.json", &page)]);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("unknown.archa");
    std::fs::write(&path, zip_bytes).unwrap();

    let opened = electron::open(&path).unwrap();
    assert!(
        opened
            .report
            .unknown_fields
            .contains(&"nodes.nd01.futureProp".to_owned())
    );
    assert!(
        opened
            .report
            .unknown_fields
            .contains(&"variables[0].futureVarProp".to_owned())
    );
    assert!(
        opened
            .report
            .unknown_fields
            .contains(&"comments[0].futureCommentProp".to_owned())
    );
}

#[test]
fn future_version_and_invalid_format_are_rejected() {
    let manifest = json!({
        "format": "archa",
        "formatVersion": 99,
        "id": "doc0fut001",
        "name": "Future",
        "createdWith": "archadev",
        "pages": []
    });
    let document = json!({ "variables": [], "comments": [] });
    let bytes = build_archa_zip(&manifest, &document, &[]);
    assert!(matches!(
        electron::decode(&bytes),
        Err(StorageError::FutureVersion {
            found: 99,
            supported: 5
        })
    ));

    let bad_manifest = json!({
        "format": "other",
        "formatVersion": 5,
        "id": "doc0bad001",
        "name": "Bad",
        "createdWith": "archadev",
        "pages": []
    });
    let bad_bytes = build_archa_zip(&bad_manifest, &document, &[]);
    assert!(matches!(
        electron::decode(&bad_bytes),
        Err(StorageError::LegacyFormat(_))
    ));
}

#[test]
fn project_files_finds_only_archa_files_in_design_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let design = tmp.path().join(".design");
    std::fs::create_dir_all(&design).unwrap();
    std::fs::write(design.join("one.archa"), b"a").unwrap();
    std::fs::write(design.join("two.ARCHA"), b"b").unwrap();
    std::fs::write(design.join("notes.txt"), b"c").unwrap();

    let found = electron::project_files(tmp.path());
    assert_eq!(found.len(), 2);
}

#[test]
fn real_electron_deck_archa_loads_reorders_saves_and_reloads_losslessly() {
    let archa_path = fixtures_dir().join("deck.archa");
    let opened = electron::open(&archa_path).unwrap();
    let expected_json: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(fixtures_dir().join("deck.expected.json")).unwrap(),
    )
    .unwrap();
    let opened_json = serde_json::to_value(&opened.document).unwrap();
    assert!(
        archa_models::dropped_paths(&expected_json, &opened_json).is_empty(),
        "deck.archa load must not drop any fields from deck.expected.json"
    );
    let mut doc = opened.document;
    let slides_page = doc
        .pages
        .iter()
        .find(|p| p.name == "Slides")
        .expect("deck.archa should have a Slides page");
    let root = slides_page.root_id.clone();

    let original_order = match doc.nodes.get(&root) {
        Some(archa_models::Node::Page(p)) => p.children.clone(),
        _ => panic!("deck.archa root should be a page"),
    };
    assert!(
        original_order.len() >= 2,
        "deck.archa fixture should contain multiple slides"
    );

    // Reorder last slide to index 0 using the same `move` op emitted by SlidesPanel.
    let moved_id = original_order.last().unwrap().clone();
    let move_op: archa_models::Op = serde_json::from_value(json!({
        "op": "move",
        "id": moved_id,
        "parentId": root,
        "index": 0
    }))
    .unwrap();
    archa_models::apply_ops(&mut doc, &[move_op]).unwrap();

    // Save to a fresh .archa file via JSON round-trip and reload.
    let tmp = tempfile::tempdir().unwrap();
    let saved_path = tmp.path().join("deck-saved.json");
    std::fs::write(&saved_path, serde_json::to_string_pretty(&doc).unwrap()).unwrap();
    let reloaded: Document =
        serde_json::from_str(&std::fs::read_to_string(&saved_path).unwrap()).unwrap();

    assert_eq!(reloaded, doc);
    reloaded.validate().unwrap();
    match reloaded.nodes.get(&root) {
        Some(archa_models::Node::Page(p)) => {
            assert_eq!(p.children.first(), Some(&moved_id));
            assert_eq!(p.children.len(), original_order.len());
        }
        _ => panic!("expected page root after reload"),
    }
}
