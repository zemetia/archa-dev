use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};

use archa_api::ipc::IpcServer;
use archa_api::{Api, BrowserControl, ToolResult};
use archa_mcp::McpServer;
use serde_json::{Value, json};

fn server() -> McpServer {
    McpServer::new(Arc::new(Api::in_memory().unwrap()))
}

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("crates")
        .join("common")
        .join("archa-storage")
        .join("tests")
        .join("fixtures")
        .join("legacy")
        .join(name)
}

#[test]
fn lists_tools() {
    let r = server()
        .handle(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}))
        .unwrap();
    let tools = r["result"]["tools"].as_array().unwrap();
    for name in [
        "list_documents",
        "open_document",
        "new_document",
        "save_document",
        "get_state",
        "list_frames",
    ] {
        assert!(
            tools.iter().any(|t| t["name"] == name),
            "missing tool {name}"
        );
    }
}

#[test]
fn notifications_get_no_reply() {
    assert!(
        server()
            .handle(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
            .is_none()
    );
}

#[test]
fn unknown_method_is_a_jsonrpc_error() {
    let r = server()
        .handle(&json!({"jsonrpc":"2.0","id":2,"method":"nope"}))
        .unwrap();
    assert_eq!(r["error"]["code"], -32601);
}

#[test]
fn stdio_loop_answers_line_by_line() {
    let input = b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\nnot json\n";
    let mut out = Vec::new();
    server().serve(&input[..], &mut out).unwrap();
    let lines: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines[0]["id"], 7);
    assert_eq!(lines[1]["error"]["code"], -32700);
}

fn call(server: &McpServer, name: &str, arguments: &Value) -> Value {
    server
        .handle(&json!({
            "jsonrpc":"2.0","id":1,"method":"tools/call",
            "params": { "name": name, "arguments": arguments }
        }))
        .unwrap()["result"]
        .clone()
}

#[test]
fn document_tool_without_document_is_a_tool_error() {
    let r = call(&server(), "list_frames", &json!({}));
    assert_eq!(r["isError"], true);
    assert!(
        r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("active document")
    );
}

#[test]
fn document_tool_with_document_works() {
    let api = Arc::new(Api::in_memory().unwrap());
    let doc = api.create_document("Deck").unwrap();
    let server = McpServer::new(api);
    let r = call(
        &server,
        "list_frames",
        &json!({ "doc": doc.id().to_string() }),
    );
    assert_eq!(r["isError"], false);
}

struct McpProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl McpProcess {
    fn spawn(data_dir: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_archa-mcp"))
            .arg("--data-dir")
            .arg(data_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            stdin,
            stdout,
            next_id: 1,
        }
    }

    fn rpc(&mut self, method: &str, params: &Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        writeln!(self.stdin, "{req}").unwrap();
        self.stdin.flush().unwrap();
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], id);
        reply
    }

    fn call_tool(&mut self, name: &str, arguments: &Value) -> Value {
        let reply = self.rpc(
            "tools/call",
            &json!({ "name": name, "arguments": arguments }),
        );
        reply["result"].clone()
    }
}

impl Drop for McpProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn stdio_headless_exercises_all_stage2_tools_and_save_writes_the_archa_back() {
    let data_dir = tempfile::tempdir().unwrap();
    // Save writes the opened file, so the test works on a copy of the fixture.
    let archa_path = data_dir.path().join("all-nodes.archa");
    std::fs::copy(fixture_path("all-nodes.archa"), &archa_path).unwrap();
    let before_bytes = std::fs::read(&archa_path).unwrap();

    let mut proc = McpProcess::spawn(data_dir.path());
    let init = proc.rpc("initialize", &json!({}));
    assert_eq!(init["result"]["serverInfo"]["name"], "archadev");

    let list = proc.rpc("tools/list", &json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    for expected in [
        "list_documents",
        "open_document",
        "new_document",
        "save_document",
        "get_state",
        "list_frames",
    ] {
        assert!(
            tools.iter().any(|t| t["name"] == expected),
            "missing {expected}"
        );
    }
    assert!(
        tools.iter().all(|t| !t["name"]
            .as_str()
            .unwrap_or_default()
            .starts_with("browser_")),
        "headless mode must not expose browser tools"
    );

    let created = proc.call_tool("new_document", &json!({ "name": "Headless Deck" }));
    assert_eq!(created["isError"], false);
    assert!(
        created["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Headless Deck")
    );

    let docs = proc.call_tool("list_documents", &json!({}));
    assert_eq!(docs["isError"], false);
    assert!(
        docs["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Headless Deck")
    );

    let opened = proc.call_tool(
        "open_document",
        &json!({ "path": archa_path.display().to_string() }),
    );
    assert_eq!(opened["isError"], false);
    assert!(
        opened["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("doc0all001")
    );

    let state = proc.call_tool("get_state", &json!({}));
    assert_eq!(state["isError"], false);
    let state_text = state["content"][0]["text"].as_str().unwrap();
    assert!(state_text.contains("Acme Coffee Co."));
    assert!(state_text.contains(".archa file; save_document writes it back"));

    let frames = proc.call_tool("list_frames", &json!({}));
    assert_eq!(frames["isError"], false);
    let frames_json: Value =
        serde_json::from_str(frames["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_ne!(frames_json["frames"].as_array().unwrap().len(), 0);

    let saved = proc.call_tool("save_document", &json!({}));
    assert_eq!(saved["isError"], false);
    assert!(
        saved["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Saved")
    );

    drop(proc);
    // the file was rewritten in place and still opens with the same content
    assert_ne!(before_bytes, std::fs::read(&archa_path).unwrap());
    let other_data = tempfile::tempdir().unwrap();
    let mut again = McpProcess::spawn(other_data.path());
    again.rpc("initialize", &json!({}));
    let reopened = again.call_tool(
        "open_document",
        &json!({ "path": archa_path.display().to_string() }),
    );
    assert_eq!(reopened["isError"], false);
    assert!(
        reopened["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("doc0all001")
    );
}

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
        Ok(b"\x89PNG\r\n\x1a\nshot".to_vec())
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
fn stdio_proxies_to_live_pipe_when_desktop_is_running_including_browser_tools() {
    let data_dir = tempfile::tempdir().unwrap();
    let api = Arc::new(
        Api::open_in_dir(data_dir.path())
            .unwrap()
            .with_browser(Arc::new(FakeBrowser::default())),
    );
    let _ipc = IpcServer::start_in_dir(api.clone(), data_dir.path()).unwrap();

    let mut proc = McpProcess::spawn(data_dir.path());
    let _ = proc.rpc("initialize", &json!({}));
    let list = proc.rpc("tools/list", &json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    for expected in [
        "list_documents",
        "open_document",
        "new_document",
        "save_document",
        "get_state",
        "browser_navigate",
        "browser_read_source",
        "browser_screenshot",
    ] {
        assert!(
            tools.iter().any(|t| t["name"] == expected),
            "missing {expected}"
        );
    }

    // Mutates live workspace in the running desktop's Api.
    let created = proc.call_tool("new_document", &json!({ "name": "Live Canvas" }));
    assert_eq!(created["isError"], false);
    assert_eq!(api.get_state(None).unwrap().document.name, "Live Canvas");

    let deck = fixture_path("deck.archa");
    let opened = proc.call_tool(
        "open_document",
        &json!({ "path": deck.display().to_string() }),
    );
    assert_eq!(opened["isError"], false);
    assert_eq!(api.get_state(None).unwrap().pages.len(), 2);

    let nav = proc.call_tool("browser_navigate", &json!({ "url": "https://example.org" }));
    assert_eq!(nav["isError"], false);
    let src = proc.call_tool("browser_read_source", &json!({}));
    assert_eq!(src["isError"], false);
    assert!(
        src["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("https://example.org")
    );

    let shot = proc.call_tool("browser_screenshot", &json!({}));
    assert_eq!(shot["isError"], false);
    assert_eq!(shot["content"][0]["type"], "image");
    assert_eq!(shot["content"][0]["mimeType"], "image/png");
}

#[test]
fn desktop_tool_error_is_returned_once_without_retry_or_headless_fallback() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingDown {
        calls: Arc<AtomicUsize>,
    }

    impl BrowserControl for CountingDown {
        fn navigate(&self, _: &str) -> ToolResult<()> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Err(archa_api::ToolError::BrowserUnavailable)
        }
        fn click(&self, _: &str) -> ToolResult<()> {
            Err(archa_api::ToolError::BrowserUnavailable)
        }
        fn type_text(&self, _: &str, _: &str) -> ToolResult<()> {
            Err(archa_api::ToolError::BrowserUnavailable)
        }
        fn screenshot(&self, _: bool) -> ToolResult<Vec<u8>> {
            Err(archa_api::ToolError::BrowserUnavailable)
        }
        fn read_source(&self) -> ToolResult<String> {
            Err(archa_api::ToolError::BrowserUnavailable)
        }
    }

    let data_dir = tempfile::tempdir().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let api = Arc::new(
        Api::open_in_dir(data_dir.path())
            .unwrap()
            .with_browser(Arc::new(CountingDown {
                calls: calls.clone(),
            })),
    );
    let _ipc = IpcServer::start_in_dir(api, data_dir.path()).unwrap();

    let mcp = McpServer::in_data_dir(data_dir.path().to_path_buf());
    let res = call(
        &mcp,
        "browser_navigate",
        &json!({ "url": "https://example.com" }),
    );
    assert_eq!(res["isError"], true);
    let text = res["content"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("browser") && !text.contains("unknown tool"),
        "expected desktop BrowserUnavailable error, got: {text}"
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "tool-level error must not be retried or fall back to headless"
    );
}

#[test]
fn canvas_tools_work_and_return_errors_without_headless_fallback() {
    let data_dir = tempfile::tempdir().unwrap();
    let api = Arc::new(Api::open_in_dir(data_dir.path()).unwrap());
    let _ipc = IpcServer::start_in_dir(api.clone(), data_dir.path()).unwrap();

    let mcp = McpServer::in_data_dir(data_dir.path().to_path_buf());
    let created = call(&mcp, "new_document", &json!({ "name": "MCP Canvas" }));
    assert_eq!(created["isError"], false);

    let frame = call(
        &mcp,
        "create_node",
        &json!({ "node": { "type": "frame", "name": "Board", "width": 500, "height": 400 } }),
    );
    assert_eq!(frame["isError"], false);
    let parsed: Value =
        serde_json::from_str(frame["content"][0]["text"].as_str().unwrap()).unwrap();
    let frame_id = parsed["id"].as_str().unwrap().to_owned();

    let outline = call(&mcp, "inspect", &json!({}));
    assert_eq!(outline["isError"], false);
    assert!(
        outline["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Board")
    );

    // Invalid canvas call over pipe returns isError: true without falling back.
    let bad = call(
        &mcp,
        "update_node",
        &json!({ "id": frame_id, "patch": { "id": "forbidden" } }),
    );
    assert_eq!(bad["isError"], true);
    assert!(
        bad["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("cannot be changed")
    );
}

#[test]
fn server_binding_routes_omitted_doc_and_injects_parent_thread_id() {
    let api = Arc::new(
        Api::in_memory()
            .unwrap()
            .with_worker_runner(Arc::new(|_wid, task| Ok(format!("ok: {task}")))),
    );
    let doc_a = api.create_document("Doc A").unwrap();
    // Creating Doc B second makes Doc B the active document.
    let doc_b = api.create_document("Doc B").unwrap();

    let server = McpServer::new(api.clone()).with_binding(archa_mcp::ServerBinding {
        doc: Some(doc_a.id().to_string()),
        agent: Some("agy".to_owned()),
        thread_id: Some("lead-thread-1".to_owned()),
    });

    // Omitting `doc` must route to bound doc_a, NOT active doc_b.
    let created = call(
        &server,
        "create_node",
        &json!({ "node": { "type": "frame", "name": "BoundFrame", "width": 100, "height": 100 } }),
    );
    assert_eq!(created["isError"], false);

    let frames_a = call(&server, "list_frames", &json!({}));
    assert!(
        frames_a["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("BoundFrame")
    );
    let frames_b = call(
        &server,
        "list_frames",
        &json!({ "doc": doc_b.id().to_string() }),
    );
    assert!(
        !frames_b["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("BoundFrame")
    );

    // `delegate` without `parentThreadId` picks up bound `thread_id`.
    let worker = call(
        &server,
        "delegate",
        &json!({ "name": "w1", "task": "build card" }),
    );
    assert_eq!(worker["isError"], false);
    let worker_json: Value =
        serde_json::from_str(worker["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(worker_json["parentThreadId"], "lead-thread-1");
}

#[test]
fn stdio_bin_accepts_doc_agent_thread_flags_and_env() {
    let data_dir = tempfile::tempdir().unwrap();
    let api = Arc::new(Api::open_in_dir(data_dir.path()).unwrap());
    let doc_a = api.create_document("EnvDoc A").unwrap();
    let doc_b = api.create_document("EnvDoc B").unwrap();
    let _ipc = IpcServer::start_in_dir(api.clone(), data_dir.path()).unwrap();

    // 1. CLI flags --doc / --agent / --thread
    let mut child_flag = Command::new(env!("CARGO_BIN_EXE_archa-mcp"))
        .args([
            "--data-dir",
            data_dir.path().to_str().unwrap(),
            "--doc",
            &doc_a.id().to_string(),
            "--agent",
            "agy",
            "--thread",
            "thr-flag",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child_flag.stdin.take().unwrap();
        let mut stdout = BufReader::new(child_flag.stdout.take().unwrap());
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "create_node",
                "arguments": { "node": { "type": "frame", "name": "FlagFrame", "width": 80, "height": 80 } }
            }
        });
        writeln!(stdin, "{req}").unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["result"]["isError"], false, "flag reply: {reply}");
    }
    let _ = child_flag.kill();
    let _ = child_flag.wait();

    // 2. Env vars ARCHA_DOC_ID / ARCHA_AGENT / ARCHA_THREAD_ID
    let mut child_env = Command::new(env!("CARGO_BIN_EXE_archa-mcp"))
        .args(["--data-dir", data_dir.path().to_str().unwrap()])
        .env("ARCHA_DOC_ID", doc_b.id().to_string())
        .env("ARCHA_AGENT", "claude")
        .env("ARCHA_THREAD_ID", "thr-env")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child_env.stdin.take().unwrap();
        let mut stdout = BufReader::new(child_env.stdout.take().unwrap());
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "create_node",
                "arguments": { "node": { "type": "frame", "name": "EnvFrame", "width": 80, "height": 80 } }
            }
        });
        writeln!(stdin, "{req}").unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["result"]["isError"], false, "env reply: {reply}");
    }
    let _ = child_env.kill();
    let _ = child_env.wait();

    let a_json = api.get_document(doc_a.id()).unwrap();
    let b_json = api.get_document(doc_b.id()).unwrap();
    let a_str = serde_json::to_string(&a_json).unwrap();
    let b_str = serde_json::to_string(&b_json).unwrap();
    assert!(a_str.contains("FlagFrame") && !a_str.contains("EnvFrame"));
    assert!(b_str.contains("EnvFrame") && !b_str.contains("FlagFrame"));
}

#[test]
fn glossary_tools_work_over_mcp() {
    let srv = server();
    let list_res = srv
        .handle(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}))
        .unwrap();
    let tools = list_res["result"]["tools"].as_array().unwrap();
    for name in ["glossary_search", "glossary_get", "glossary_list"] {
        assert!(
            tools.iter().any(|t| t["name"] == name),
            "missing tool {name}"
        );
    }

    let cats = call(&srv, "glossary_list", &json!({ "domain": "database" }));
    assert_eq!(cats["isError"], false);
    let cats_json: Value =
        serde_json::from_str(cats["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(cats_json["total"], 351);

    let hits = call(
        &srv,
        "glossary_search",
        &json!({ "query": "b-tree index", "domain": "database", "limit": 3 }),
    );
    assert_eq!(hits["isError"], false);
    let hits_json: Value =
        serde_json::from_str(hits["content"][0]["text"].as_str().unwrap()).unwrap();
    let first_id = hits_json[0]["id"].as_str().unwrap();
    assert_eq!(first_id, "btree-index");
    assert!(hits_json[0].get("definition").is_none());

    let full = call(&srv, "glossary_get", &json!({ "ids": [first_id] }));
    assert_eq!(full["isError"], false);
    let full_json: Value =
        serde_json::from_str(full["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(full_json[0]["id"], "btree-index");
    assert!(full_json[0]["prompt_snippet"].is_string());
}
