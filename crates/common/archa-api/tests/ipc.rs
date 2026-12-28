use std::sync::{Arc, Mutex};

use archa_api::ipc::{IpcClient, IpcServer, discovery_path};
use archa_api::{Api, BrowserControl, ToolError, ToolResult};
use serde_json::json;

#[derive(Default)]
struct FakeBrowser {
    urls: Mutex<Vec<String>>,
}

impl BrowserControl for FakeBrowser {
    fn navigate(&self, url: &str) -> ToolResult<()> {
        self.urls.lock().unwrap().push(url.to_owned());
        Ok(())
    }
    fn click(&self, _: &str) -> ToolResult<()> {
        Ok(())
    }
    fn type_text(&self, _: &str, _: &str) -> ToolResult<()> {
        Ok(())
    }
    fn screenshot(&self, _: bool) -> ToolResult<Vec<u8>> {
        Ok(b"\x89PNG\r\n\x1a\nfake".to_vec())
    }
    fn read_source(&self) -> ToolResult<String> {
        let last = self
            .urls
            .lock()
            .unwrap()
            .last()
            .cloned()
            .unwrap_or_default();
        Ok(format!("<html><body>{last}</body></html>"))
    }
}

#[test]
fn ipc_server_exposes_live_api_and_browser_tools_over_local_pipe() {
    let dir = tempfile::tempdir().unwrap();
    let fake_browser = Arc::new(FakeBrowser::default());
    let api = Arc::new(
        Api::open_in_dir(dir.path())
            .unwrap()
            .with_browser(fake_browser.clone()),
    );

    // Not running yet -> None.
    assert!(IpcClient::connect_data_dir(dir.path()).unwrap().is_none());

    let server = IpcServer::start_in_dir(api.clone(), dir.path()).unwrap();
    assert!(
        server.acl_verified(),
        "pipe DACL must exclude Everyone/Anonymous"
    );
    assert!(discovery_path(dir.path()).exists());

    let client = IpcClient::connect_data_dir(dir.path())
        .unwrap()
        .expect("pipe should be reachable while server runs");
    client.ping().unwrap();

    // Lists workspace + document + browser tools.
    let tools = client.list_tools().unwrap();
    let names: Vec<&str> = tools
        .iter()
        .filter_map(|t| t.get("name").and_then(|n| n.as_str()))
        .collect();
    for expected in [
        "list_documents",
        "open_document",
        "new_document",
        "save_document",
        "get_state",
        "list_frames",
        "browser_navigate",
        "browser_read_source",
        "browser_screenshot",
    ] {
        assert!(names.contains(&expected), "missing tool {expected}");
    }

    // Creating a document over the pipe updates the server's live workspace.
    let created = client
        .call_tool(None, "new_document", json!({ "name": "Live Pipe Doc" }))
        .unwrap();
    assert!(created.as_str().unwrap().contains("Live Pipe Doc"));
    assert_eq!(api.list_documents().unwrap().len(), 1);
    assert!(api.get_state(None).unwrap().active);

    // Browser global tool runs over the pipe against the injected BrowserControl.
    client
        .call_tool(
            None,
            "browser_navigate",
            json!({ "url": "https://example.com" }),
        )
        .unwrap();
    let html = client
        .call_tool(None, "browser_read_source", json!({}))
        .unwrap();
    assert_eq!(
        html["html"],
        "<html><body>https://example.com</body></html>"
    );

    // Second concurrent client works while the first stays connected.
    let second = IpcClient::connect_data_dir(dir.path())
        .unwrap()
        .expect("second client should connect concurrently");
    let state_text = second.call_tool(None, "get_state", json!({})).unwrap();
    assert!(state_text.as_str().unwrap().contains("Live Pipe Doc"));

    drop(client);
    drop(second);
    drop(server);

    assert!(
        !discovery_path(dir.path()).exists(),
        "discovery file cleaned up on shutdown"
    );
    assert!(IpcClient::connect_data_dir(dir.path()).unwrap().is_none());
}

#[test]
fn browser_unavailable_error_propagates_over_ipc() {
    struct Down;
    impl BrowserControl for Down {
        fn navigate(&self, _: &str) -> ToolResult<()> {
            Err(ToolError::BrowserUnavailable)
        }
        fn click(&self, _: &str) -> ToolResult<()> {
            Err(ToolError::BrowserUnavailable)
        }
        fn type_text(&self, _: &str, _: &str) -> ToolResult<()> {
            Err(ToolError::BrowserUnavailable)
        }
        fn screenshot(&self, _: bool) -> ToolResult<Vec<u8>> {
            Err(ToolError::BrowserUnavailable)
        }
        fn read_source(&self) -> ToolResult<String> {
            Err(ToolError::BrowserUnavailable)
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let api = Arc::new(
        Api::open_in_dir(dir.path())
            .unwrap()
            .with_browser(Arc::new(Down)),
    );
    let _server = IpcServer::start_in_dir(api, dir.path()).unwrap();
    let client = IpcClient::connect_data_dir(dir.path()).unwrap().unwrap();
    let err = client
        .call_tool(
            None,
            "browser_navigate",
            json!({ "url": "https://example.com" }),
        )
        .unwrap_err();
    assert!(err.to_string().contains("browser"));
    assert_eq!(err.code(), "tool");
}

#[test]
fn mutating_ipc_calls_notify_document_changed() {
    let dir = tempfile::tempdir().unwrap();
    let api = Arc::new(Api::open_in_dir(dir.path()).unwrap());
    let changed = Arc::new(Mutex::new(Vec::<String>::new()));
    let changed_cb = changed.clone();
    let _server = IpcServer::start_in_dir_with_notifier(api, dir.path(), move |id, _origin| {
        changed_cb.lock().unwrap().push(id.to_owned());
    })
    .unwrap();

    let client = IpcClient::connect_data_dir(dir.path()).unwrap().unwrap();
    // Read-only calls do not emit.
    client.ping().unwrap();
    let _ = client.call_tool(None, "list_documents", json!({})).unwrap();
    assert!(changed.lock().unwrap().is_empty());

    // Mutating call emits the created document id.
    let _ = client
        .call_tool(None, "new_document", json!({ "name": "Notified Doc" }))
        .unwrap();
    let _ = client.call_tool(None, "get_state", json!({})).unwrap();
    let _ = client.call_tool(None, "list_frames", json!({})).unwrap();
    let _ = client.call_tool(None, "save_document", json!({})).unwrap();

    let events = changed.lock().unwrap().clone();
    assert_eq!(
        events.len(),
        2,
        "expected new_document + save_document notifications, got {events:?}"
    );
    assert_eq!(events[0], events[1]);
}

#[test]
fn canvas_tools_round_trip_undo_redo_and_errors_over_pipe() {
    let dir = tempfile::tempdir().unwrap();
    let api = Arc::new(Api::open_in_dir(dir.path()).unwrap());
    let changed = Arc::new(Mutex::new(Vec::<String>::new()));
    let changed_cb = changed.clone();
    let _server =
        IpcServer::start_in_dir_with_notifier(api.clone(), dir.path(), move |id, _origin| {
            changed_cb.lock().unwrap().push(id.to_owned());
        })
        .unwrap();

    let client = IpcClient::connect_data_dir(dir.path()).unwrap().unwrap();
    let _ = client
        .call_tool(None, "new_document", json!({ "name": "Live Canvas" }))
        .unwrap();

    // Create frame + rect via pipe.
    let frame = client
        .call_tool(
            None,
            "create_node",
            json!({
                "node": { "type": "frame", "name": "Hero", "width": 400, "height": 300 }
            }),
        )
        .unwrap();
    let frame_id = frame["id"].as_str().unwrap().to_owned();

    let rect = client
        .call_tool(
            None,
            "create_node",
            json!({
                "parent": frame_id,
                "node": { "type": "rect", "name": "CTA", "width": 120, "height": 40 }
            }),
        )
        .unwrap();
    let rect_id = rect["id"].as_str().unwrap().to_owned();

    // Update name over pipe.
    client
        .call_tool(
            None,
            "update_node",
            json!({ "id": rect_id, "patch": { "name": "Primary CTA", "cornerRadius": 10 } }),
        )
        .unwrap();
    let outline = client
        .call_tool(None, "inspect", json!({ "depth": 3 }))
        .unwrap();
    assert!(outline.as_str().unwrap().contains("Primary CTA"));

    // Undo and redo over pipe share history with Api.
    let undo_text = client.call_tool(None, "undo", json!({})).unwrap();
    assert!(undo_text.as_str().unwrap().contains("Undid"));
    let node_after_undo = client
        .call_tool(None, "get_node", json!({ "id": rect_id }))
        .unwrap();
    assert_eq!(node_after_undo["name"], "CTA");

    let redo_text = client.call_tool(None, "redo", json!({})).unwrap();
    assert!(redo_text.as_str().unwrap().contains("Redid"));
    let node_after_redo = client
        .call_tool(None, "get_node", json!({ "id": rect_id }))
        .unwrap();
    assert_eq!(node_after_redo["name"], "Primary CTA");

    // Tool-level error propagates cleanly over pipe (no transport failure).
    let err = client
        .call_tool(
            None,
            "update_node",
            json!({ "id": "missing_node", "patch": { "name": "Nope" } }),
        )
        .unwrap_err();
    assert_eq!(err.code(), "tool");
    assert!(err.to_string().contains("missing_node"));

    // Verify every mutation emitted document_changed (new_document + create frame + create rect + update + undo + redo = 6).
    let events = changed.lock().unwrap().clone();
    assert_eq!(events.len(), 6, "got {events:?}");
}
