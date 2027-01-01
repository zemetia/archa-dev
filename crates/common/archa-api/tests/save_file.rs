//! Saving to `.archa` files through the API: first save, Save, Save As, round trip, conflicts and error paths.

use std::path::Path;

use archa_api::{Api, ApiError, DocumentSource};
use serde_json::json;

const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

fn tool(api: &Api, doc: &str, name: &str, args: serde_json::Value) -> serde_json::Value {
    api.call_tool(Some(doc), name, args).unwrap()
}

/// A document with a frame, a text layer and an image layer.
fn poster(api: &Api) -> archa_models::Document {
    let doc = api.create_document("Poster").unwrap();
    let id = doc.id().as_str().to_owned();
    let frame = tool(
        api,
        &id,
        "create_node",
        json!({ "node": { "type": "frame", "name": "Hero", "width": 800, "height": 600 } }),
    );
    let frame_id = frame["id"].as_str().unwrap().to_owned();
    tool(
        api,
        &id,
        "create_node",
        json!({ "parent": frame_id, "node": { "type": "text", "name": "Title", "text": "Halo ArchaDev" } }),
    );
    tool(
        api,
        &id,
        "create_node",
        json!({ "parent": frame_id, "node": { "type": "image", "name": "Pic", "src": PIXEL, "width": 64, "height": 64 } }),
    );
    api.get_document(doc.id()).unwrap()
}

fn is_dirty(api: &Api, id: &str) -> bool {
    api.list_documents()
        .unwrap()
        .iter()
        .find(|d| d.id.as_str() == id)
        .is_some_and(|d| d.dirty)
}

fn path_str(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn first_save_writes_a_file_and_reopening_gives_the_same_document() {
    let data = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(data.path()).unwrap();
    let original = poster(&api);

    // no extension given: `.archa` is added
    let wanted = out.path().join("poster");
    let saved = api
        .save_document(Some(original.id().as_str()), Some(path_str(&wanted)))
        .unwrap();
    let file = out.path().join("poster.archa");
    assert!(file.is_file());
    assert_eq!(saved.source, DocumentSource::Legacy);
    assert!(!saved.dirty);
    assert!(saved.path.as_deref().unwrap().ends_with("poster.archa"));

    // a fresh process (new workspace, same data dir) opens the file: identical document
    drop(api);
    let again = Api::open_in_dir(data.path()).unwrap();
    let opened = again.open_document(path_str(&file)).unwrap();
    assert_eq!(again.get_document(&opened.summary.id).unwrap(), original);
    // the file owns the document: the stored copy is gone, it is not listed twice
    let listed = again.list_documents().unwrap();
    assert_eq!(listed.iter().filter(|d| d.id == *original.id()).count(), 1);
}

#[test]
fn untitled_documents_take_the_file_name() {
    let api = Api::in_memory().unwrap();
    let out = tempfile::tempdir().unwrap();
    let doc = api.create_document("Untitled").unwrap();
    let saved = api
        .save_document(
            Some(doc.id().as_str()),
            Some(path_str(&out.path().join("Brosur.archa"))),
        )
        .unwrap();
    assert_eq!(saved.name, "Brosur");
    let reopened = Api::in_memory()
        .unwrap()
        .open_document(path_str(&out.path().join("Brosur.archa")))
        .unwrap();
    assert_eq!(reopened.summary.name, "Brosur");
}

#[test]
fn save_rewrites_the_file_in_place_and_clears_dirty() {
    let api = Api::in_memory().unwrap();
    let out = tempfile::tempdir().unwrap();
    let doc = poster(&api);
    let id = doc.id().as_str().to_owned();
    let file = out.path().join("p.archa");
    api.save_document(Some(&id), Some(path_str(&file))).unwrap();

    tool(
        &api,
        &id,
        "create_node",
        json!({ "node": { "type": "frame", "name": "Extra" } }),
    );
    assert!(is_dirty(&api, &id), "edits of a file document are unsaved");

    let before = std::fs::read(&file).unwrap();
    let saved = api.save_document(Some(&id), None).unwrap();
    assert!(!saved.dirty);
    assert_eq!(saved.source, DocumentSource::Legacy);
    assert_ne!(std::fs::read(&file).unwrap(), before);

    let reopened = Api::in_memory().unwrap();
    let opened = reopened.open_document(path_str(&file)).unwrap();
    assert_eq!(
        reopened.get_document(&opened.summary.id).unwrap(),
        api.get_document(doc.id()).unwrap()
    );
}

#[test]
fn save_as_leaves_the_first_file_alone_and_brings_its_assets() {
    let api = Api::in_memory().unwrap();
    let out = tempfile::tempdir().unwrap();
    let doc = poster(&api);
    let id = doc.id().as_str().to_owned();
    let first = out.path().join("one.archa");
    api.save_document(Some(&id), Some(path_str(&first)))
        .unwrap();

    // an `asset:` image lives in the data folder next to the file
    let images = out.path().join("one-data").join("assets").join("images");
    std::fs::create_dir_all(&images).unwrap();
    std::fs::write(images.join("a.png"), b"pixels").unwrap();
    let first_bytes = std::fs::read(&first).unwrap();

    let second = out.path().join("two.archa");
    let saved = api
        .save_document(Some(&id), Some(path_str(&second)))
        .unwrap();
    assert!(saved.path.as_deref().unwrap().ends_with("two.archa"));
    assert_eq!(std::fs::read(&first).unwrap(), first_bytes);
    assert_eq!(
        api.read_asset(doc.id(), "asset:images/a.png").unwrap(),
        b"pixels"
    );
    assert!(
        out.path()
            .join("two-data")
            .join("assets")
            .join("images")
            .join("a.png")
            .is_file()
    );
}

#[test]
fn a_file_already_open_in_another_tab_is_not_overwritten() {
    let api = Api::in_memory().unwrap();
    let out = tempfile::tempdir().unwrap();
    let a = api.create_document("A").unwrap();
    let b = api.create_document("B").unwrap();
    let file = out.path().join("a.archa");
    api.save_document(Some(a.id().as_str()), Some(path_str(&file)))
        .unwrap();
    let before = std::fs::read(&file).unwrap();

    let err = api
        .save_document(Some(b.id().as_str()), Some(path_str(&file)))
        .unwrap_err();
    assert!(matches!(err, ApiError::Conflict(_)), "{err}");
    assert!(err.to_string().contains("already open"), "{err}");
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

#[test]
fn failures_say_what_went_wrong_and_keep_the_document_unsaved() {
    let api = Api::in_memory().unwrap();
    let out = tempfile::tempdir().unwrap();
    let doc = poster(&api);
    let id = doc.id().as_str().to_owned();
    let file = out.path().join("p.archa");
    api.save_document(Some(&id), Some(path_str(&file))).unwrap();
    tool(
        &api,
        &id,
        "create_node",
        json!({ "node": { "type": "frame", "name": "More" } }),
    );

    // the folder disappears between the dialog and the write
    std::fs::remove_dir_all(out.path()).unwrap();
    let err = api.save_document(Some(&id), None).unwrap_err();
    assert_eq!(err.code(), "storage");
    let msg = err.to_string();
    assert!(
        msg.contains("cannot save")
            && msg.contains("p.archa")
            && msg.contains("folder does not exist"),
        "{msg}"
    );
    assert!(is_dirty(&api, &id), "a failed save must stay unsaved");

    let relative = api
        .save_document(Some(&id), Some("relative.archa"))
        .unwrap_err();
    assert!(
        relative.to_string().contains("must be absolute"),
        "{relative}"
    );
}

#[test]
fn without_a_file_save_still_goes_to_the_store() {
    let data = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(data.path()).unwrap();
    let doc = api.create_document("Stored").unwrap();
    let saved = api.save_document(Some(doc.id().as_str()), None).unwrap();
    assert_eq!(saved.source, DocumentSource::Store);
    drop(api);
    assert!(
        Api::open_in_dir(data.path())
            .unwrap()
            .get_document(doc.id())
            .is_ok()
    );
}
