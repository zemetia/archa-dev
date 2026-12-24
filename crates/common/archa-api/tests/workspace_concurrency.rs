use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use archa_api::dto::ImportCaptureRequest;
use archa_api::{Api, BrowserControl, ToolError, ToolResult};
use archa_models::Op;
use serde_json::{Value, json};

/// Mock browser that notifies when `navigate` is entered and blocks until released.
/// Simulates a WebView2 CDP call waiting on the UI thread: if the global workspace mutex
/// is held during `navigate`, any concurrent workspace access on the "UI" thread deadlocks.
struct BarrierBrowser {
    entered_tx: Mutex<Option<mpsc::SyncSender<()>>>,
    release_rx: Mutex<mpsc::Receiver<()>>,
    payload: String,
}

impl BarrierBrowser {
    fn new(payload: String) -> (Arc<Self>, mpsc::Receiver<()>, mpsc::SyncSender<()>) {
        let (entered_tx, entered_rx) = mpsc::sync_channel(1);
        let (release_tx, release_rx) = mpsc::sync_channel(1);
        let browser = Arc::new(Self {
            entered_tx: Mutex::new(Some(entered_tx)),
            release_rx: Mutex::new(release_rx),
            payload,
        });
        (browser, entered_rx, release_tx)
    }
}

impl BrowserControl for BarrierBrowser {
    fn navigate(&self, _url: &str) -> ToolResult<()> {
        if let Some(tx) = self.entered_tx.lock().unwrap().take() {
            let _ = tx.send(());
        }
        self.release_rx
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| ToolError::Browser("test barrier timed out (deadlock?)".to_owned()))?;
        Ok(())
    }
    fn click(&self, _selector: &str) -> ToolResult<()> {
        Ok(())
    }
    fn type_text(&self, _selector: &str, _text: &str) -> ToolResult<()> {
        Ok(())
    }
    fn screenshot(&self, _full_page: bool) -> ToolResult<Vec<u8>> {
        Ok(Vec::new())
    }
    fn read_source(&self) -> ToolResult<String> {
        Ok(String::new())
    }
    fn run_action(&self, action: &str, input: &Value) -> ToolResult<Value> {
        match action {
            "resize" => Ok(json!({ "ok": true })),
            "evaluate" => {
                let expr = input
                    .get("expression")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if let Some(after_o) = expr.split("const o = ").nth(1) {
                    let start: usize = after_o
                        .split(';')
                        .next()
                        .unwrap_or("0")
                        .trim()
                        .parse()
                        .unwrap_or(0);
                    let utf16: Vec<u16> = self.payload.encode_utf16().collect();
                    let start = start.min(utf16.len());
                    let mut end = (start + 256 * 1024).min(utf16.len());
                    if end > start
                        && end < utf16.len()
                        && (0xD800..=0xDBFF).contains(&utf16[end - 1])
                    {
                        end -= 1;
                    }
                    let slice = String::from_utf16(&utf16[start..end]).unwrap_or_default();
                    Ok(json!({ "result": { "value": slice } }))
                } else if expr.contains("delete window.__archaCapture") {
                    Ok(json!({ "result": { "value": true } }))
                } else if expr.contains("__archaCapture = __out") {
                    Ok(json!({ "result": { "value": self.payload.len() } }))
                } else {
                    Ok(json!({ "result": { "value": 900 } }))
                }
            }
            _ => Err(ToolError::BrowserUnavailable),
        }
    }
}

fn minimal_capture_payload() -> String {
    json!({
        "url": "https://example.com",
        "title": "Captured",
        "viewport": { "width": 1440, "height": 900 },
        "height": 600,
        "sections": [
            {
                "i": 0, "name": "Hero", "tag": "section",
                "path": "body > section:nth-child(1)",
                "x": 0, "y": 0, "w": 1440, "h": 600,
                "copy": [{ "tag": "h1", "text": "Welcome" }]
            }
        ],
        "tokens": { "background": "#ffffff" },
        "assets": [],
        "layout": {
            "x": 0, "y": 0, "w": 1440, "h": 600, "tag": "body",
            "fills": [{ "type": "solid", "color": "#ffffff" }],
            "strokes": [], "sides": {}, "effects": [],
            "radius": 0, "opacity": 1, "clip": false,
            "children": [
                {
                    "k": "text", "x": 80, "y": 100, "w": 400, "h": 48,
                    "text": "Welcome", "font": "Inter",
                    "size": 40, "weight": 700, "lh": 1.2, "ls": -1,
                    "color": "#111111", "align": "left", "lines": 1, "spans": []
                }
            ]
        },
        "boxes": 1,
        "truncated": false
    })
    .to_string()
}

#[test]
fn import_capture_does_not_hold_workspace_mutex_while_browser_waits() {
    let (browser, entered_rx, release_tx) = BarrierBrowser::new(minimal_capture_payload());
    let api = Arc::new(Api::in_memory().unwrap().with_browser(browser));
    let doc1 = api.create_document("Target").unwrap();
    let doc1_id = doc1.id().clone();

    let api_worker = Arc::clone(&api);
    let (done_tx, done_rx) = mpsc::sync_channel(1);
    let worker_doc = doc1_id.clone();
    let handle = std::thread::spawn(move || {
        let res = api_worker.import_capture_url(&ImportCaptureRequest {
            doc_id: Some(worker_doc),
            url: "https://example.com".to_owned(),
            section: None,
            viewport: Some("desktop".to_owned()),
            name: Some("Captured".to_owned()),
            x: Some(0.0),
            y: Some(0.0),
        });
        let _ = done_tx.send(res);
    });

    entered_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("worker must reach browser navigate");

    // Simulate the UI thread accessing workspace state while CDP is blocked.
    // If `with_document_tool` held the global workspace mutex, every call below would deadlock.
    let fetched = api
        .get_document(&doc1_id)
        .expect("get_document must not deadlock");
    assert_eq!(fetched.name(), "Target");
    let state = api
        .get_state(Some(doc1_id.as_str()))
        .expect("get_state must not deadlock");
    assert_eq!(state.document.id, doc1_id);
    let list = api
        .list_documents()
        .expect("list_documents must not deadlock");
    assert_eq!(list.len(), 1);

    // Mutating a different document must also proceed immediately without waiting on CDP.
    let doc2 = api
        .create_document("Other")
        .expect("create_document must not deadlock");
    let renamed = api
        .rename_document(doc2.id(), "Other Renamed")
        .expect("rename_document on other doc must not deadlock");
    assert_eq!(renamed.name, "Other Renamed");

    // Only release the browser call AFTER verifying all workspace operations succeeded.
    release_tx.send(()).unwrap();
    let outcome = done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("import_capture must finish promptly after release")
        .expect("import_capture should succeed when target doc was not concurrently edited");
    assert_eq!(outcome.doc_id, doc1_id);
    handle.join().unwrap();
}

#[test]
fn concurrent_edit_during_import_capture_returns_conflict_without_clobbering() {
    let (browser, entered_rx, release_tx) = BarrierBrowser::new(minimal_capture_payload());
    let api = Arc::new(Api::in_memory().unwrap().with_browser(browser));
    let doc = api.create_document("Shared").unwrap();
    let doc_id = doc.id().clone();
    let root_id = doc.pages[0].root_id.clone();

    let api_worker = Arc::clone(&api);
    let (done_tx, done_rx) = mpsc::sync_channel(1);
    let worker_doc = doc_id.clone();
    let handle = std::thread::spawn(move || {
        let res = api_worker.import_capture_url(&ImportCaptureRequest {
            doc_id: Some(worker_doc),
            url: "https://example.com".to_owned(),
            section: None,
            viewport: Some("desktop".to_owned()),
            name: Some("Captured".to_owned()),
            x: Some(0.0),
            y: Some(0.0),
        });
        let _ = done_tx.send(res);
    });

    entered_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("worker must reach browser navigate");

    // Concurrent mutation on the SAME document while capture runs outside the lock.
    let mut patch = serde_json::Map::new();
    patch.insert("name".to_owned(), json!("ConcurrentRoot"));
    let applied = api
        .apply_ops(
            &doc_id,
            &[Op::Update {
                id: root_id.clone(),
                patch,
            }],
        )
        .expect("concurrent apply_ops must not deadlock");
    assert_eq!(applied.revision, 1);

    release_tx.send(()).unwrap();
    let err = done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("import_capture must finish promptly")
        .expect_err("stale capture commit must fail with Conflict");
    assert_eq!(err.code(), "conflict");

    // Concurrent edit must remain intact.
    let after = api.get_document(&doc_id).unwrap();
    assert_eq!(after.node(&root_id).unwrap().base().name, "ConcurrentRoot");
    handle.join().unwrap();
}

#[test]
fn concurrent_rename_during_import_capture_returns_conflict() {
    let (browser, entered_rx, release_tx) = BarrierBrowser::new(minimal_capture_payload());
    let api = Arc::new(Api::in_memory().unwrap().with_browser(browser));
    let doc = api.create_document("Original Name").unwrap();
    let doc_id = doc.id().clone();

    let api_worker = Arc::clone(&api);
    let (done_tx, done_rx) = mpsc::sync_channel(1);
    let worker_doc = doc_id.clone();
    let handle = std::thread::spawn(move || {
        let res = api_worker.import_capture_url(&ImportCaptureRequest {
            doc_id: Some(worker_doc),
            url: "https://example.com".to_owned(),
            section: None,
            viewport: Some("desktop".to_owned()),
            name: Some("Captured".to_owned()),
            x: Some(0.0),
            y: Some(0.0),
        });
        let _ = done_tx.send(res);
    });

    entered_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("worker must reach browser navigate");

    let summary = api
        .rename_document(&doc_id, "Renamed Name")
        .expect("concurrent rename_document must not deadlock");
    assert_eq!(summary.name, "Renamed Name");

    release_tx.send(()).unwrap();
    let err = done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("import_capture must finish promptly")
        .expect_err("stale capture commit must fail with Conflict after rename");
    assert_eq!(err.code(), "conflict");
    assert_eq!(api.get_document(&doc_id).unwrap().name(), "Renamed Name");
    handle.join().unwrap();
}

#[test]
fn concurrent_readers_and_writers_complete_without_deadlock() {
    let api = Arc::new(Api::in_memory().unwrap());
    let doc = api.create_document("Stress").unwrap();
    let doc_id = doc.id().clone();
    let root_id = doc.pages[0].root_id.clone();

    let (done_tx, done_rx) = mpsc::channel();
    let mut handles = Vec::new();
    for i in 0..4 {
        let api_w = Arc::clone(&api);
        let id = doc_id.clone();
        let rid = root_id.clone();
        let tx = done_tx.clone();
        handles.push(std::thread::spawn(move || {
            for j in 0..15 {
                let mut patch = serde_json::Map::new();
                patch.insert("name".to_owned(), json!(format!("w{i}-{j}")));
                api_w
                    .apply_ops(
                        &id,
                        &[Op::Update {
                            id: rid.clone(),
                            patch,
                        }],
                    )
                    .unwrap();
            }
            let _ = tx.send(());
        }));
    }
    for _ in 0..4 {
        let api_r = Arc::clone(&api);
        let id = doc_id.clone();
        let tx = done_tx.clone();
        handles.push(std::thread::spawn(move || {
            for _ in 0..25 {
                let _ = api_r.get_document(&id).unwrap();
                let _ = api_r.get_state(Some(id.as_str())).unwrap();
                let _ = api_r.list_documents().unwrap();
            }
            let _ = tx.send(());
        }));
    }
    drop(done_tx);

    for _ in 0..8 {
        done_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("concurrent readers/writers timed out (deadlock?)");
    }
    for h in handles {
        h.join().unwrap();
    }
}
