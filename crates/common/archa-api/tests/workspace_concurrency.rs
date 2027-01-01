use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use archa_api::dto::ImportCaptureRequest;
use archa_api::{Api, BrowserControl, ToolError, ToolResult};
use archa_models::Op;
use serde_json::{Value, json};

/// Generous deadlock-detection timeout so slow CI runners never flake.
const WAIT_TIMEOUT: Duration = Duration::from_secs(30);

/// Mock browser that signals every time `navigate` is entered and optionally blocks
/// per-attempt so tests can coordinate concurrent mutations deterministically.
struct SequencedBrowser {
    entered_tx: Mutex<mpsc::SyncSender<usize>>,
    release_rx: Mutex<mpsc::Receiver<()>>,
    attempts: AtomicUsize,
    block_up_to: usize,
    payload: String,
}

impl SequencedBrowser {
    fn new(
        payload: String,
        block_up_to: usize,
    ) -> (Arc<Self>, mpsc::Receiver<usize>, mpsc::SyncSender<()>) {
        let (entered_tx, entered_rx) = mpsc::sync_channel(8);
        let (release_tx, release_rx) = mpsc::sync_channel(8);
        let browser = Arc::new(Self {
            entered_tx: Mutex::new(entered_tx),
            release_rx: Mutex::new(release_rx),
            attempts: AtomicUsize::new(0),
            block_up_to,
            payload,
        });
        (browser, entered_rx, release_tx)
    }

    fn attempts(&self) -> usize {
        self.attempts.load(Ordering::SeqCst)
    }
}

impl BrowserControl for SequencedBrowser {
    fn navigate(&self, _url: &str) -> ToolResult<()> {
        let attempt = self.attempts.fetch_add(1, Ordering::SeqCst);
        let _ = self.entered_tx.lock().unwrap().try_send(attempt);
        if attempt < self.block_up_to {
            self.release_rx
                .lock()
                .unwrap()
                .recv_timeout(WAIT_TIMEOUT)
                .map_err(|_| ToolError::Browser("test barrier timed out (deadlock?)".to_owned()))?;
        }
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

fn capture_request(doc_id: archa_core::Id, name: &str) -> ImportCaptureRequest {
    ImportCaptureRequest {
        doc_id: Some(doc_id),
        url: "https://example.com".to_owned(),
        section: None,
        viewport: Some("desktop".to_owned()),
        name: Some(name.to_owned()),
        x: Some(0.0),
        y: Some(0.0),
    }
}

fn rename_node_op(id: &archa_core::Id, name: &str) -> Op {
    let mut patch = serde_json::Map::new();
    patch.insert("name".to_owned(), json!(name));
    Op::Update {
        id: id.clone(),
        patch,
    }
}

#[test]
fn import_capture_does_not_hold_workspace_mutex_while_browser_waits() {
    let (browser, entered_rx, release_tx) = SequencedBrowser::new(minimal_capture_payload(), 1);
    let api = Arc::new(Api::in_memory().unwrap().with_browser(browser));
    let doc1 = api.create_document("Target").unwrap();
    let doc1_id = doc1.id().clone();

    let api_worker = Arc::clone(&api);
    let (done_tx, done_rx) = mpsc::sync_channel(1);
    let worker_doc = doc1_id.clone();
    let handle = std::thread::spawn(move || {
        let _ = done_tx.send(api_worker.import_capture_url(&capture_request(worker_doc, "Cap")));
    });

    assert_eq!(
        entered_rx
            .recv_timeout(WAIT_TIMEOUT)
            .expect("worker must reach browser navigate"),
        0
    );

    // Simulate the UI thread accessing workspace state while CDP is blocked.
    // If `with_document_tool` held the global workspace mutex, every call below would deadlock.
    assert_eq!(api.get_document(&doc1_id).unwrap().name(), "Target");
    assert_eq!(
        api.get_state(Some(doc1_id.as_str())).unwrap().document.id,
        doc1_id
    );
    assert_eq!(api.list_documents().unwrap().len(), 1);

    // Mutating a different document must also proceed immediately without waiting on CDP.
    let doc2 = api.create_document("Other").unwrap();
    assert_eq!(
        api.rename_document(doc2.id(), "Other Renamed")
            .unwrap()
            .name,
        "Other Renamed"
    );

    release_tx.send(()).unwrap();
    let outcome = done_rx
        .recv_timeout(WAIT_TIMEOUT)
        .expect("import_capture must finish promptly after release")
        .expect("import_capture should succeed when target doc was not concurrently edited");
    assert_eq!(outcome.doc_id, doc1_id);
    handle.join().unwrap();
}

#[test]
fn single_concurrent_edit_triggers_retry_once_and_preserves_both_changes() {
    let (browser, entered_rx, release_tx) = SequencedBrowser::new(minimal_capture_payload(), 1);
    let api = Arc::new(Api::in_memory().unwrap().with_browser(browser.clone()));
    let doc = api.create_document("Shared").unwrap();
    let doc_id = doc.id().clone();
    let root_id = doc.pages[0].root_id.clone();

    let api_worker = Arc::clone(&api);
    let (done_tx, done_rx) = mpsc::sync_channel(1);
    let worker_doc = doc_id.clone();
    let handle = std::thread::spawn(move || {
        let _ = done_tx.send(api_worker.import_capture_url(&capture_request(worker_doc, "Cap")));
    });

    assert_eq!(entered_rx.recv_timeout(WAIT_TIMEOUT).unwrap(), 0);

    // Concurrent edit while attempt 0 is outside the lock.
    let applied = api
        .apply_ops(&doc_id, &[rename_node_op(&root_id, "ConcurrentRoot")])
        .unwrap();
    assert_eq!(applied.revision, 1);

    // Release attempt 0; attempt 1 runs without blocking against the fresh snapshot.
    release_tx.send(()).unwrap();
    let outcome = done_rx
        .recv_timeout(WAIT_TIMEOUT)
        .expect("retry must finish promptly")
        .expect("single concurrent edit must be retried automatically and succeed");
    assert_eq!(browser.attempts(), 2);

    let after = api.get_document(&doc_id).unwrap();
    assert_eq!(after.node(&root_id).unwrap().base().name, "ConcurrentRoot");
    assert!(after.node(&outcome.root_id).is_some());
    handle.join().unwrap();
}

#[test]
fn repeated_concurrent_edits_return_conflict_without_clobbering() {
    let (browser, entered_rx, release_tx) = SequencedBrowser::new(minimal_capture_payload(), 2);
    let api = Arc::new(Api::in_memory().unwrap().with_browser(browser.clone()));
    let doc = api.create_document("Shared").unwrap();
    let doc_id = doc.id().clone();
    let root_id = doc.pages[0].root_id.clone();

    let api_worker = Arc::clone(&api);
    let (done_tx, done_rx) = mpsc::sync_channel(1);
    let worker_doc = doc_id.clone();
    let handle = std::thread::spawn(move || {
        let _ = done_tx.send(api_worker.import_capture_url(&capture_request(worker_doc, "Cap")));
    });

    // Attempt 0 blocked -> concurrent edit #1.
    assert_eq!(entered_rx.recv_timeout(WAIT_TIMEOUT).unwrap(), 0);
    api.apply_ops(&doc_id, &[rename_node_op(&root_id, "EditOne")])
        .unwrap();
    release_tx.send(()).unwrap();

    // Attempt 1 (retry) blocked -> concurrent edit #2.
    assert_eq!(entered_rx.recv_timeout(WAIT_TIMEOUT).unwrap(), 1);
    api.rename_document(&doc_id, "RenamedTwice").unwrap();
    release_tx.send(()).unwrap();

    let err = done_rx
        .recv_timeout(WAIT_TIMEOUT)
        .expect("import_capture must finish promptly")
        .expect_err("persistent conflict after retry must return Conflict");
    assert_eq!(err.code(), "conflict");
    assert_eq!(browser.attempts(), 2);

    let after = api.get_document(&doc_id).unwrap();
    assert_eq!(after.name(), "RenamedTwice");
    assert_eq!(after.node(&root_id).unwrap().base().name, "EditOne");
    handle.join().unwrap();
}

#[test]
fn two_concurrent_tools_on_same_doc_retry_and_preserve_both_edits() {
    let (browser, entered_rx, release_tx) = SequencedBrowser::new(minimal_capture_payload(), 2);
    let api = Arc::new(Api::in_memory().unwrap().with_browser(browser));
    let doc = api.create_document("TwoTools").unwrap();
    let doc_id = doc.id().clone();

    let api_a = Arc::clone(&api);
    let doc_a = doc_id.clone();
    let (tx_a, rx_a) = mpsc::sync_channel(1);
    let h_a = std::thread::spawn(move || {
        let _ = tx_a.send(api_a.import_capture_url(&capture_request(doc_a, "CapA")));
    });

    let api_b = Arc::clone(&api);
    let doc_b = doc_id.clone();
    let (tx_b, rx_b) = mpsc::sync_channel(1);
    let h_b = std::thread::spawn(move || {
        let _ = tx_b.send(api_b.import_capture_url(&capture_request(doc_b, "CapB")));
    });

    // Both tools enter their first attempt concurrently before either commits.
    let _ = entered_rx.recv_timeout(WAIT_TIMEOUT).unwrap();
    let _ = entered_rx.recv_timeout(WAIT_TIMEOUT).unwrap();

    // Release both: one commits first, the other sees stale base_revision and retries automatically.
    release_tx.send(()).unwrap();
    release_tx.send(()).unwrap();

    let out_a = rx_a
        .recv_timeout(WAIT_TIMEOUT)
        .expect("tool A must finish")
        .expect("tool A must succeed");
    let out_b = rx_b
        .recv_timeout(WAIT_TIMEOUT)
        .expect("tool B must finish")
        .expect("tool B must succeed after automatic retry");

    let after = api.get_document(&doc_id).unwrap();
    assert!(
        after.node(&out_a.root_id).is_some(),
        "CapA must be preserved"
    );
    assert!(
        after.node(&out_b.root_id).is_some(),
        "CapB must be preserved"
    );
    h_a.join().unwrap();
    h_b.join().unwrap();
}

#[test]
fn undo_redo_concurrent_with_tool_does_not_deadlock_or_corrupt() {
    let (browser, entered_rx, release_tx) = SequencedBrowser::new(minimal_capture_payload(), 1);
    let api = Arc::new(Api::in_memory().unwrap().with_browser(browser.clone()));
    let doc = api.create_document("UndoRedo").unwrap();
    let doc_id = doc.id().clone();
    let root_id = doc.pages[0].root_id.clone();

    let api_worker = Arc::clone(&api);
    let worker_doc = doc_id.clone();
    let (done_tx, done_rx) = mpsc::sync_channel(1);
    let handle = std::thread::spawn(move || {
        let _ = done_tx.send(api_worker.import_capture_url(&capture_request(worker_doc, "Cap")));
    });

    assert_eq!(entered_rx.recv_timeout(WAIT_TIMEOUT).unwrap(), 0);

    // Run apply -> undo -> redo while the tool is blocked outside the workspace lock.
    api.apply_ops(&doc_id, &[rename_node_op(&root_id, "Step1")])
        .unwrap();
    let undone = api
        .undo_document(&doc_id)
        .unwrap()
        .expect("undo must succeed");
    assert_eq!(undone.revision, 2);
    let redone = api
        .redo_document(&doc_id)
        .unwrap()
        .expect("redo must succeed");
    assert_eq!(redone.revision, 3);

    release_tx.send(()).unwrap();
    let outcome = done_rx
        .recv_timeout(WAIT_TIMEOUT)
        .expect("tool must finish")
        .expect("tool must retry against rev 3 and succeed");
    assert_eq!(browser.attempts(), 2);

    let after = api.get_document(&doc_id).unwrap();
    assert_eq!(after.node(&root_id).unwrap().base().name, "Step1");
    assert!(after.node(&outcome.root_id).is_some());
    handle.join().unwrap();
}

#[test]
fn save_document_concurrent_with_edits_preserves_latest_revision_and_dirty_flag() {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../archa-storage/tests/fixtures/legacy/all-nodes.archa");
    // Save writes the opened file back, so work on a copy, never on the fixture.
    let dir = tempfile::tempdir().unwrap();
    let fixture = dir.path().join("all-nodes.archa");
    std::fs::copy(&source, &fixture).unwrap();
    let api = Arc::new(Api::in_memory().unwrap());
    let opened = api
        .open_document(fixture.to_str().unwrap())
        .expect("open legacy fixture");
    let doc_id = opened.summary.id.clone();
    let root_id = api.get_document(&doc_id).unwrap().pages[0].root_id.clone();

    let (done_tx, done_rx) = mpsc::channel();
    let api_w = Arc::clone(&api);
    let id_w = doc_id.clone();
    let rid_w = root_id.clone();
    let tx_w = done_tx.clone();
    let writer = std::thread::spawn(move || {
        for i in 0..20 {
            api_w
                .apply_ops(&id_w, &[rename_node_op(&rid_w, &format!("Edit-{i}"))])
                .unwrap();
        }
        let _ = tx_w.send(());
    });

    let api_s = Arc::clone(&api);
    let id_s = doc_id.clone();
    let tx_s = done_tx.clone();
    let saver = std::thread::spawn(move || {
        for _ in 0..20 {
            // An edit that lands while the file is written keeps the document dirty; a save never loses it.
            api_s.save_document(Some(id_s.as_str()), None).unwrap();
        }
        let _ = tx_s.send(());
    });
    drop(done_tx);

    for _ in 0..2 {
        done_rx
            .recv_timeout(WAIT_TIMEOUT)
            .expect("concurrent save/edit timed out (deadlock?)");
    }
    writer.join().unwrap();
    saver.join().unwrap();

    // Final save guarantees the latest edit is in the file and the doc is clean.
    let final_summary = api.save_document(Some(doc_id.as_str()), None).unwrap();
    assert!(!final_summary.dirty);
    let final_doc = api.get_document(&doc_id).unwrap();
    assert_eq!(final_doc.node(&root_id).unwrap().base().name, "Edit-19");
    let on_disk = archa_storage::legacy::electron::open(&fixture)
        .unwrap()
        .document;
    assert_eq!(on_disk.node(&root_id).unwrap().base().name, "Edit-19");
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
                api_w
                    .apply_ops(&id, &[rename_node_op(&rid, &format!("w{i}-{j}"))])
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
            .recv_timeout(WAIT_TIMEOUT)
            .expect("concurrent readers/writers timed out (deadlock?)");
    }
    for h in handles {
        h.join().unwrap();
    }
}
