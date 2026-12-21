use archa_models::Document;
use archa_storage::{Storage, legacy::electron};

#[test]
fn documents_round_trip() {
    let storage = Storage::in_memory().unwrap();
    let doc = Document::new("Deck");
    storage.documents().save(&doc).unwrap();
    assert_eq!(
        storage.documents().get(doc.id()).unwrap(),
        Some(doc.clone())
    );
    assert_eq!(storage.documents().list().unwrap()[0].name, "Deck");
    assert!(storage.documents().delete(doc.id()).unwrap());
    assert!(storage.documents().get(doc.id()).unwrap().is_none());
}

#[test]
fn save_twice_updates_in_place() {
    let storage = Storage::in_memory().unwrap();
    let mut doc = Document::new("One");
    storage.documents().save(&doc).unwrap();
    doc.meta.name = "Two".into();
    storage.documents().save(&doc).unwrap();
    let list = storage.documents().list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "Two");
}

#[test]
fn settings_round_trip() {
    let storage = Storage::in_memory().unwrap();
    assert_eq!(storage.settings().get("theme").unwrap(), None);
    storage.settings().set("theme", "dark").unwrap();
    storage.settings().set("theme", "light").unwrap();
    assert_eq!(
        storage.settings().get("theme").unwrap().as_deref(),
        Some("light")
    );
}

#[test]
fn file_database_persists_across_opens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("archa.db");
    let doc = Document::new("Kept");
    Storage::open(&path)
        .unwrap()
        .documents()
        .save(&doc)
        .unwrap();
    assert!(
        Storage::open(&path)
            .unwrap()
            .documents()
            .get(doc.id())
            .unwrap()
            .is_some()
    );
}

#[test]
fn legacy_scan_reports_missing_entries() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("mcp.json"), "{}").unwrap();
    let found: Vec<_> = electron::scan(dir.path())
        .into_iter()
        .filter(|e| e.exists)
        .map(|e| e.name)
        .collect();
    assert_eq!(found, ["mcp.json"]);
}
