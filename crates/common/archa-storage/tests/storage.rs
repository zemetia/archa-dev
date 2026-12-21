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

#[test]
fn loads_stage1_v1_document_body_fixture() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("archa.db");
    let storage = Storage::open(&db_path).unwrap();

    // Seed a raw Stage 1 v1 row directly in SQLite (before the v5 Electron document format migration).
    let v1_body = include_str!("fixtures/document_v1.json");
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    conn.execute(
        "INSERT INTO documents (id, title, format_version, body, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 1, 1)",
        rusqlite::params!["v1doc001", "Stage 1 Deck", 1, v1_body],
    )
    .unwrap();
    drop(conn);

    let list = storage.documents().list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].pages, 1);

    let id = archa_core::Id::parse("v1doc001").unwrap();
    let doc = storage
        .documents()
        .get(&id)
        .unwrap()
        .expect("v1 document should migrate and load");
    assert_eq!(doc.name(), "Stage 1 Deck");
    assert_eq!(doc.meta.format_version, archa_models::FORMAT_VERSION);
    assert_eq!(doc.pages.len(), 1);
    assert_eq!(doc.frames().len(), 1);
    assert_eq!(doc.frames()[0].base().name, "Cover");
    assert_eq!(doc.nodes.len(), 3); // page root + frame + rect child
    doc.validate().unwrap();
}
