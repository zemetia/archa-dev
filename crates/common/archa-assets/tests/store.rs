use std::fs;
use std::path::Path;

use archa_assets::layout::TOP_FOLDERS;
use archa_assets::migrate::migrate_legacy;
use archa_assets::{
    AssetError, AssetKind, AssetStore, Filter, FolderNode, ImportRequest, Origin, Sort,
};

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

/// Minimal valid 2x3 RGB PNG generated with the `image` crate via raw encoding fallback:
/// we encode a tiny BMP or use a hardcoded 1x1 PNG.
const ONE_BY_ONE_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

fn find_node<'a>(node: &'a FolderNode, path: &str) -> Option<&'a FolderNode> {
    if node.path == path {
        return Some(node);
    }
    for child in &node.children {
        if let Some(found) = find_node(child, path) {
            return Some(found);
        }
    }
    None
}

#[test]
fn open_creates_all_top_folders() {
    let dir = tempfile::tempdir().unwrap();
    let store = AssetStore::open(dir.path().join("assets")).unwrap();
    for folder in TOP_FOLDERS {
        assert!(store.root().join(folder).is_dir(), "missing {folder}");
    }
}

#[test]
fn import_copies_indexes_and_deduplicates_by_content() {
    let dir = tempfile::tempdir().unwrap();
    let store = AssetStore::open(dir.path().join("assets")).unwrap();
    let src1 = dir.path().join("photo.png");
    let src2 = dir.path().join("photo-copy.png");
    write_file(&src1, ONE_BY_ONE_PNG);
    write_file(&src2, ONE_BY_ONE_PNG);

    let first = store
        .import(ImportRequest::new(src1, Origin::Imported))
        .unwrap();
    assert_eq!(first.path, "images/photo.png");
    assert_eq!(first.kind, AssetKind::Image);
    assert_eq!(first.origin, Origin::Imported);
    assert_eq!(first.size, ONE_BY_ONE_PNG.len() as u64);
    assert_eq!(first.sha256.len(), 64);
    assert_eq!(first.width, Some(1));
    assert_eq!(first.height, Some(1));
    assert_eq!(first.source.as_deref(), Some("photo.png"));
    assert!(store.root().join(&first.path).is_file());

    // Importing identical bytes returns the existing entry without creating a second file.
    let second = store
        .import(ImportRequest::new(src2, Origin::Downloaded))
        .unwrap();
    assert_eq!(second.path, first.path);
    assert_eq!(second.sha256, first.sha256);
    assert!(!store.root().join("images/photo-copy.png").exists());
    assert_eq!(
        store
            .list("images", true, &Filter::default(), Sort::NameAsc)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn name_collision_appends_numeric_suffix() {
    let dir = tempfile::tempdir().unwrap();
    let store = AssetStore::open(dir.path().join("assets")).unwrap();

    let a = dir.path().join("a.txt");
    let b = dir.path().join("b.txt");
    let c = dir.path().join("c.txt");
    write_file(&a, b"first");
    write_file(&b, b"second");
    write_file(&c, b"third");

    let mut r1 = ImportRequest::new(a, Origin::Imported);
    r1.name = Some("note.txt".to_owned());
    let mut r2 = ImportRequest::new(b, Origin::Imported);
    r2.name = Some("note.txt".to_owned());
    let mut r3 = ImportRequest::new(c, Origin::Imported);
    r3.name = Some("note.txt".to_owned());

    let e1 = store.import(r1).unwrap();
    let e2 = store.import(r2).unwrap();
    let e3 = store.import(r3).unwrap();
    assert_eq!(e1.path, "misc/note.txt");
    assert_eq!(e2.path, "misc/note-2.txt");
    assert_eq!(e3.path, "misc/note-3.txt");
}

#[test]
fn import_bytes_and_register_existing() {
    let dir = tempfile::tempdir().unwrap();
    let store = AssetStore::open(dir.path().join("assets")).unwrap();

    let e = store
        .import_bytes(b"hello world", "greet.txt", None, Origin::Imported, None)
        .unwrap();
    assert_eq!(e.path, "misc/greet.txt");
    assert_eq!(e.size, 11);

    // Dedupe via import_bytes.
    let e2 = store
        .import_bytes(
            b"hello world",
            "other.txt",
            None,
            Origin::AiGenerated,
            Some("gen".to_owned()),
        )
        .unwrap();
    assert_eq!(e2.path, e.path);

    // register_existing replaces entry for same path.
    let direct = store.root().join("generated/video/out.mp4");
    write_file(&direct, b"mp4-data");
    let r1 = store
        .register_existing("generated/video/out.mp4", Origin::Exported, None)
        .unwrap();
    assert_eq!(r1.kind, AssetKind::Video);
    assert_eq!(r1.origin, Origin::Exported);

    write_file(&direct, b"mp4-data-longer");
    let r2 = store
        .register_existing(
            "generated/video/out.mp4",
            Origin::Exported,
            Some("render".to_owned()),
        )
        .unwrap();
    assert_eq!(r2.size, 15);
    assert_eq!(r2.source.as_deref(), Some("render"));
    assert_eq!(
        store
            .list("generated/video", true, &Filter::default(), Sort::NameAsc)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn import_refuses_over_max_bytes_and_directory() {
    let dir = tempfile::tempdir().unwrap();
    let store = AssetStore::open(dir.path().join("assets")).unwrap();

    let big = dir.path().join("big.bin");
    write_file(&big, b"0123456789");
    let mut req = ImportRequest::new(big, Origin::Imported);
    req.max_bytes = Some(5);
    assert!(matches!(store.import(req), Err(AssetError::Invalid(_))));

    let sub = dir.path().join("a-dir");
    fs::create_dir_all(&sub).unwrap();
    assert!(matches!(
        store.import(ImportRequest::new(sub, Origin::Imported)),
        Err(AssetError::Invalid(_))
    ));
}

#[test]
fn path_traversal_and_absolute_paths_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let store = AssetStore::open(dir.path().join("assets")).unwrap();

    for bad in ["../x", "images/../../x", "C:/Windows/System32", "a/../b"] {
        assert!(
            matches!(
                store.list(bad, true, &Filter::default(), Sort::NameAsc),
                Err(AssetError::UnsafePath(_))
            ),
            "list should refuse {bad}"
        );
        assert!(
            matches!(store.mkdir(bad), Err(AssetError::UnsafePath(_))),
            "mkdir should refuse {bad}"
        );
        assert!(
            matches!(store.rename(bad, "ok"), Err(AssetError::UnsafePath(_))),
            "rename should refuse {bad}"
        );
        assert!(
            matches!(store.move_to(bad, "images"), Err(AssetError::UnsafePath(_))),
            "move_to src should refuse {bad}"
        );
        assert!(
            matches!(
                store.move_to("images/a.png", bad),
                Err(AssetError::UnsafePath(_))
            ),
            "move_to dest should refuse {bad}"
        );
        assert!(
            matches!(store.delete(bad), Err(AssetError::UnsafePath(_))),
            "delete should refuse {bad}"
        );
    }
}

fn seed_three_for_list(root: &Path) -> AssetStore {
    let store = AssetStore::open(root.to_path_buf()).unwrap();
    let e_b = store
        .import_bytes(b"bb", "beta.txt", None, Origin::Imported, None)
        .unwrap();
    let e_a = store
        .import_bytes(b"aaaa", "alpha.svg", None, Origin::AiGenerated, None)
        .unwrap();
    let e_c = store
        .import_bytes(b"c", "gamma.mp3", None, Origin::Downloaded, None)
        .unwrap();

    // Rewrite index with deterministic added_at values so Newest/Oldest are exact.
    let idx_path = store.root().join(".index.json");
    let mut raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&idx_path).unwrap()).unwrap();
    for item in raw["entries"].as_array_mut().unwrap() {
        let p = item["path"].as_str().unwrap();
        let ts = match p {
            x if x == e_b.path => 200,
            x if x == e_a.path => 300,
            x if x == e_c.path => 100,
            _ => 0,
        };
        item["addedAt"] = serde_json::json!(ts);
    }
    fs::write(&idx_path, serde_json::to_vec(&raw).unwrap()).unwrap();
    AssetStore::open(root.to_path_buf()).unwrap()
}

#[test]
fn list_all_six_sort_orders() {
    let dir = tempfile::tempdir().unwrap();
    let store = seed_three_for_list(&dir.path().join("assets"));
    let paths = |sort: Sort| -> Vec<String> {
        store
            .list("", true, &Filter::default(), sort)
            .unwrap()
            .into_iter()
            .map(|e| e.path)
            .collect()
    };

    assert_eq!(
        paths(Sort::NameAsc),
        vec![
            "audio/gamma.mp3".to_owned(),
            "generated/images/alpha.svg".to_owned(),
            "misc/beta.txt".to_owned()
        ]
    );
    assert_eq!(
        paths(Sort::NameDesc),
        vec![
            "misc/beta.txt".to_owned(),
            "generated/images/alpha.svg".to_owned(),
            "audio/gamma.mp3".to_owned()
        ]
    );
    assert_eq!(
        paths(Sort::Newest),
        vec![
            "generated/images/alpha.svg".to_owned(),
            "misc/beta.txt".to_owned(),
            "audio/gamma.mp3".to_owned()
        ]
    );
    assert_eq!(
        paths(Sort::Oldest),
        vec![
            "audio/gamma.mp3".to_owned(),
            "misc/beta.txt".to_owned(),
            "generated/images/alpha.svg".to_owned()
        ]
    );
    assert_eq!(
        paths(Sort::Largest),
        vec![
            "generated/images/alpha.svg".to_owned(),
            "misc/beta.txt".to_owned(),
            "audio/gamma.mp3".to_owned()
        ]
    );
    assert_eq!(
        paths(Sort::Smallest),
        vec![
            "audio/gamma.mp3".to_owned(),
            "misc/beta.txt".to_owned(),
            "generated/images/alpha.svg".to_owned()
        ]
    );
}

#[test]
fn list_filters_by_kind_origin_and_depth() {
    let dir = tempfile::tempdir().unwrap();
    let store = seed_three_for_list(&dir.path().join("assets"));

    let by_kind = store
        .list(
            "",
            true,
            &Filter {
                kinds: vec![AssetKind::Svg],
                origin: None,
            },
            Sort::NameAsc,
        )
        .unwrap();
    assert_eq!(by_kind.len(), 1);
    assert_eq!(by_kind[0].path, "generated/images/alpha.svg");

    let by_origin = store
        .list(
            "",
            true,
            &Filter {
                kinds: vec![],
                origin: Some(Origin::Downloaded),
            },
            Sort::NameAsc,
        )
        .unwrap();
    assert_eq!(by_origin.len(), 1);
    assert_eq!(by_origin[0].path, "audio/gamma.mp3");

    // Non-recursive root list is empty because all 3 are in subfolders.
    assert_eq!(
        store
            .list("", false, &Filter::default(), Sort::NameAsc)
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn search_matches_path_and_source_case_insensitively() {
    let dir = tempfile::tempdir().unwrap();
    let store = AssetStore::open(dir.path().join("assets")).unwrap();

    store
        .import_bytes(
            b"1",
            "hero.png",
            None,
            Origin::Imported,
            Some("Landing Banner".to_owned()),
        )
        .unwrap();
    store
        .import_bytes(b"2", "clip.mp4", None, Origin::Imported, None)
        .unwrap();

    assert_eq!(store.search("", &Filter::default(), Sort::NameAsc).len(), 2);
    let by_source = store.search("banner", &Filter::default(), Sort::NameAsc);
    assert_eq!(by_source.len(), 1);
    assert_eq!(by_source[0].path, "images/hero.png");

    let by_path = store.search("CLIP.MP4", &Filter::default(), Sort::NameAsc);
    assert_eq!(by_path.len(), 1);
    assert_eq!(by_path[0].path, "video/clip.mp4");
}

#[test]
fn tree_includes_empty_folders_and_recursive_counts() {
    let dir = tempfile::tempdir().unwrap();
    let store = AssetStore::open(dir.path().join("assets")).unwrap();
    store.mkdir("images/empty-sub").unwrap();
    store.mkdir("images/nested/deep").unwrap();
    store
        .import_bytes(
            b"x",
            "one.txt",
            Some("images/nested/deep"),
            Origin::Imported,
            None,
        )
        .unwrap();

    let tree = store.tree().unwrap();
    assert_eq!(tree.name, "assets");
    assert_eq!(tree.path, "");
    assert_eq!(tree.count, 1);
    assert_eq!(find_node(&tree, "images/empty-sub").unwrap().count, 0);
    assert_eq!(find_node(&tree, "images/nested").unwrap().count, 1);
    assert_eq!(find_node(&tree, "images").unwrap().count, 1);
    assert!(find_node(&tree, ".tmp").is_none());
}

#[test]
fn mkdir_rename_move_delete_and_top_folder_protection() {
    let dir = tempfile::tempdir().unwrap();
    let store = AssetStore::open(dir.path().join("assets")).unwrap();

    store.mkdir("images/sub").unwrap();
    let e = store
        .import_bytes(
            b"img-1",
            "a.png",
            Some("images/sub"),
            Origin::Imported,
            None,
        )
        .unwrap();
    assert_eq!(e.path, "images/sub/a.png");

    // Rename file.
    let renamed_file = store.rename("images/sub/a.png", "b.png").unwrap();
    assert_eq!(renamed_file, "images/sub/b.png");
    assert!(store.get("images/sub/b.png").is_ok());
    assert!(matches!(
        store.get("images/sub/a.png"),
        Err(AssetError::NotFound(_))
    ));

    // Rename rejects separator.
    assert!(matches!(
        store.rename("images/sub/b.png", "x/y.png"),
        Err(AssetError::Invalid(_))
    ));

    // Rename folder updates index entry paths.
    let renamed_dir = store.rename("images/sub", "renamed").unwrap();
    assert_eq!(renamed_dir, "images/renamed");
    assert!(store.get("images/renamed/b.png").is_ok());

    // Refuse moving folder into itself.
    assert!(matches!(
        store.move_to("images/renamed", "images/renamed/child"),
        Err(AssetError::Invalid(_))
    ));

    // Move folder into misc.
    let moved_dir = store.move_to("images/renamed", "misc").unwrap();
    assert_eq!(moved_dir, "misc/renamed");
    assert!(store.get("misc/renamed/b.png").is_ok());

    // Delete folder removes indexed entries.
    let removed = store.delete("misc/renamed").unwrap();
    assert_eq!(removed, 1);
    assert!(!store.root().join("misc/renamed").exists());
    assert!(matches!(
        store.get("misc/renamed/b.png"),
        Err(AssetError::NotFound(_))
    ));

    // Top folders are protected.
    for protected in ["images", "generated/video", "generated", ""] {
        assert!(
            matches!(store.rename(protected, "nope"), Err(AssetError::Invalid(_))),
            "rename should protect {protected:?}"
        );
        assert!(
            matches!(
                store.move_to(protected, "misc"),
                Err(AssetError::Invalid(_))
            ),
            "move_to should protect {protected:?}"
        );
        assert!(
            matches!(store.delete(protected), Err(AssetError::Invalid(_))),
            "delete should protect {protected:?}"
        );
    }
}

#[test]
fn rescan_drops_missing_and_indexes_new_files() {
    let dir = tempfile::tempdir().unwrap();
    let store = AssetStore::open(dir.path().join("assets")).unwrap();
    let e = store
        .import_bytes(b"gone", "gone.txt", None, Origin::Imported, None)
        .unwrap();

    // Remove the file behind the store's back and add a new one + a dotfile.
    fs::remove_file(store.root().join(&e.path)).unwrap();
    write_file(&store.root().join("audio/track.wav"), b"RIFF");
    write_file(&store.root().join(".tmp/ignored.tmp"), b"tmp");

    store.rescan().unwrap();
    assert!(matches!(store.get(&e.path), Err(AssetError::NotFound(_))));
    let found = store.get("audio/track.wav").unwrap();
    assert_eq!(found.kind, AssetKind::Audio);
    assert_eq!(found.origin, Origin::Imported);
    assert!(matches!(
        store.get(".tmp/ignored.tmp"),
        Err(AssetError::UnsafePath(_))
    ));
}

#[test]
fn index_survives_reopen_and_corrupt_index_errors() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("assets");
    {
        let store = AssetStore::open(root.clone()).unwrap();
        store
            .import_bytes(b"persist", "keep.txt", None, Origin::Imported, None)
            .unwrap();
    }
    let reopened = AssetStore::open(root.clone()).unwrap();
    assert!(reopened.get("misc/keep.txt").is_ok());

    fs::write(root.join(".index.json"), "{ not valid json").unwrap();
    assert!(matches!(AssetStore::open(root), Err(AssetError::Json(_))));
}

#[test]
fn migrate_moves_exports_and_copies_pictures_idempotently() {
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path();
    let store = AssetStore::open(data_dir.join("assets")).unwrap();

    let export_file = data_dir.join("exports/video/demo.mp4");
    write_file(&export_file, b"video-bytes");

    let pic_file = data_dir.join("cache/video/proj-1/assets/frame.png");
    let ignored_file = data_dir.join("cache/video/proj-1/assets/notes.txt");
    write_file(&pic_file, ONE_BY_ONE_PNG);
    write_file(&ignored_file, b"not-a-picture");

    let first = migrate_legacy(data_dir, &store).unwrap();
    assert_eq!(first.moved_exports, 1);
    assert_eq!(first.copied_pictures, 1);
    assert_eq!(first.skipped, 0);

    // Export was moved and empty dir removed.
    assert!(!export_file.exists());
    assert!(!data_dir.join("exports/video").exists());
    let exported = store.get("generated/video/demo.mp4").unwrap();
    assert_eq!(exported.origin, Origin::Exported);

    // Picture was copied and original kept.
    assert!(pic_file.exists());
    let imported = store.get("images/frame.png").unwrap();
    assert_eq!(imported.origin, Origin::Imported);
    assert_eq!(imported.source.as_deref(), Some("video proj-1"));

    // Second run is a no-op (no extra moves or copies).
    let second = migrate_legacy(data_dir, &store).unwrap();
    assert_eq!(second.moved_exports, 0);
    assert_eq!(second.copied_pictures, 0);
    assert!(pic_file.exists());
}

/// The index hash is only a hint: a library file changed on disk since it was indexed must not swallow an
/// import of its old content (the import would then show the changed picture).
#[test]
fn an_import_never_dedupes_onto_a_file_that_changed_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let store = AssetStore::open(dir.path().join("assets")).unwrap();
    let original = dir.path().join("logo.png");
    write_file(&original, ONE_BY_ONE_PNG);
    let first = store
        .import(ImportRequest::new(original.clone(), Origin::Imported))
        .unwrap();

    // Another app overwrites the library copy.
    let edited = b"not the same picture any more";
    fs::write(store.root().join(&first.path), edited).unwrap();

    let again = store
        .import(ImportRequest::new(original, Origin::Imported))
        .unwrap();

    assert_ne!(again.path, first.path, "a fresh copy, not the changed file");
    assert_eq!(
        fs::read(store.root().join(&again.path)).unwrap(),
        ONE_BY_ONE_PNG
    );
    let changed = store
        .list("", true, &Filter::default(), Sort::NameAsc)
        .unwrap()
        .into_iter()
        .find(|e| e.path == first.path)
        .unwrap();
    assert_eq!(
        changed.size,
        edited.len() as u64,
        "the stale entry is refreshed"
    );
    assert_ne!(changed.sha256, again.sha256);
}

#[test]
fn an_unchanged_library_file_still_dedupes() {
    let dir = tempfile::tempdir().unwrap();
    let store = AssetStore::open(dir.path().join("assets")).unwrap();
    let src = dir.path().join("logo.png");
    write_file(&src, ONE_BY_ONE_PNG);
    let first = store
        .import(ImportRequest::new(src.clone(), Origin::Imported))
        .unwrap();
    let again = store
        .import(ImportRequest::new(src, Origin::Imported))
        .unwrap();
    assert_eq!(again.path, first.path);
}
