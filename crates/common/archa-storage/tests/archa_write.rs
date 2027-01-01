//! Saving `.archa` files: round trip of every v1 fixture, atomic writes, error messages, the data folder on Save As.

use std::path::{Path, PathBuf};

use archa_storage::StorageError;
use archa_storage::legacy::electron;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("legacy")
}

const FIXTURES: [&str; 5] = [
    "all-nodes",
    "deck",
    "legacy-v1",
    "legacy-v4-dataurl",
    "minimal-empty",
];

#[test]
fn every_v1_fixture_survives_save_and_reopen_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    for name in FIXTURES {
        let original = electron::open(&fixtures().join(format!("{name}.archa"))).unwrap();
        let target = dir.path().join(format!("{name}.archa"));
        electron::save_file(&target, &original.document).unwrap();

        let reopened = electron::open(&target).unwrap();
        assert_eq!(reopened.document, original.document, "{name}: document");
        assert_eq!(reopened.report.file_version, 5, "{name}: written as v5");
        assert!(!reopened.report.migrated, "{name}");
        assert!(
            reopened.report.unknown_fields.is_empty(),
            "{name}: {:?}",
            reopened.report.unknown_fields
        );
        assert!(reopened.report.warnings.is_empty(), "{name}");

        // saving again is byte-for-byte stable (no drift on every Ctrl+S)
        let again = dir.path().join(format!("{name}-2.archa"));
        electron::save_file(&again, &reopened.document).unwrap();
        assert_eq!(
            std::fs::read(&target).unwrap(),
            std::fs::read(&again).unwrap(),
            "{name}: stable"
        );
    }
}

#[test]
fn a_saved_file_has_the_v1_layout() {
    let original = electron::open(&fixtures().join("deck.archa")).unwrap();
    let bytes = electron::encode(&original.document).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    names.sort();
    let mut expected = vec!["document.json".to_owned(), "manifest.json".to_owned()];
    expected.extend(
        original
            .document
            .pages
            .iter()
            .map(|p| format!("pages/{}.json", p.id)),
    );
    expected.sort();
    assert_eq!(names, expected);
    let manifest: serde_json::Value =
        serde_json::from_reader(zip.by_name("manifest.json").unwrap()).unwrap();
    assert_eq!(manifest["format"], "archa");
    assert_eq!(manifest["formatVersion"], 5);
    assert!(
        manifest["pages"][0]["entry"]
            .as_str()
            .unwrap()
            .starts_with("pages/")
    );
}

#[test]
fn overwriting_is_atomic_and_leaves_no_temp_file() {
    let dir = tempfile::tempdir().unwrap();
    let doc = electron::open(&fixtures().join("deck.archa"))
        .unwrap()
        .document;
    let target = dir.path().join("deck.archa");
    electron::save_file(&target, &doc).unwrap();
    let first = std::fs::read(&target).unwrap();

    let mut renamed = doc.clone();
    renamed.meta.name = "Renamed".into();
    electron::save_file(&target, &renamed).unwrap();
    assert_ne!(std::fs::read(&target).unwrap(), first);
    assert_eq!(electron::open(&target).unwrap().document.name(), "Renamed");

    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(leftovers, vec!["deck.archa".to_owned()]);
}

#[test]
fn a_failed_write_keeps_the_previous_file() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("keep.archa");
    std::fs::write(&target, b"previous").unwrap();
    // a folder where the rename must land makes the final step fail
    let blocked = dir.path().join("blocked.archa");
    std::fs::create_dir(&blocked).unwrap();
    let err = electron::write_atomic(&blocked, b"new").unwrap_err();
    assert!(matches!(err, StorageError::Save { .. }), "{err}");
    assert_eq!(std::fs::read(&target).unwrap(), b"previous");
    let tmp_left = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().ends_with(".tmp"));
    assert!(!tmp_left, "temp file must be cleaned up");
}

#[test]
fn errors_name_the_file_and_say_why_in_plain_words() {
    let dir = tempfile::tempdir().unwrap();
    let doc = archa_models::Document::new("X");

    let missing = dir.path().join("nope").join("x.archa");
    let msg = electron::save_file(&missing, &doc).unwrap_err().to_string();
    assert!(
        msg.contains("cannot save") && msg.contains("the folder does not exist"),
        "{msg}"
    );

    let msg = electron::normalize_target("relative.archa")
        .unwrap_err()
        .to_string();
    assert!(msg.contains("must be absolute"), "{msg}");
    let msg = electron::normalize_target("  ").unwrap_err().to_string();
    assert!(msg.contains("no file name"), "{msg}");
}

#[test]
fn the_archa_extension_is_added_when_missing() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().join("plan");
    let n = |p: &Path| electron::normalize_target(&p.display().to_string()).unwrap();
    assert_eq!(n(&base), dir.path().join("plan.archa"));
    assert_eq!(
        n(&dir.path().join("plan.ARCHA")),
        dir.path().join("plan.ARCHA")
    );
    assert_eq!(
        n(&dir.path().join("plan.txt")),
        dir.path().join("plan.txt.archa")
    );
}

#[test]
fn save_as_copies_the_data_folder_and_keeps_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("a").join("one.archa");
    let to = dir.path().join("b").join("two.archa");
    std::fs::create_dir_all(from.parent().unwrap()).unwrap();
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    let images = dir
        .path()
        .join("a")
        .join("one-data")
        .join("assets")
        .join("images");
    std::fs::create_dir_all(&images).unwrap();
    std::fs::write(images.join("p.png"), b"png-bytes").unwrap();
    std::fs::create_dir_all(dir.path().join("a").join("one-data").join("chats")).unwrap();
    std::fs::write(
        dir.path()
            .join("a")
            .join("one-data")
            .join("chats")
            .join("c.json"),
        b"{}",
    )
    .unwrap();

    electron::copy_data_dir(&from, &to).unwrap();
    let copied = dir
        .path()
        .join("b")
        .join("two-data")
        .join("assets")
        .join("images")
        .join("p.png");
    assert_eq!(std::fs::read(&copied).unwrap(), b"png-bytes");
    assert!(
        dir.path()
            .join("b")
            .join("two-data")
            .join("chats")
            .join("c.json")
            .is_file()
    );
    assert!(
        images.join("p.png").is_file(),
        "the source is never touched"
    );

    // an asset the destination already has wins; the same file is a no-op
    std::fs::write(&copied, b"mine").unwrap();
    electron::copy_data_dir(&from, &to).unwrap();
    assert_eq!(std::fs::read(&copied).unwrap(), b"mine");
    electron::copy_data_dir(&from, &from).unwrap();
    assert_eq!(
        electron::read_asset(&to, "asset:images/p.png").unwrap(),
        b"mine"
    );
}

#[test]
fn pre_1_7_3_asset_folders_move_into_the_new_layout() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("old.archa");
    let old = dir.path().join("old-asset");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("x.png"), b"root-image").unwrap();
    let to = dir.path().join("new.archa");
    electron::copy_data_dir(&from, &to).unwrap();
    assert_eq!(
        electron::read_asset(&to, "asset:images/x.png").unwrap(),
        b"root-image"
    );
}
