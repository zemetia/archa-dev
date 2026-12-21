use std::sync::Arc;

use archa_api::Api;
use archa_mcp::McpServer;
use serde_json::{Value, json};

fn server() -> McpServer {
    McpServer::new(Arc::new(Api::in_memory().unwrap()))
}

#[test]
fn lists_tools() {
    let r = server()
        .handle(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}))
        .unwrap();
    let tools = r["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "list_frames"));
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
            .contains("document")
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
        &json!({ "document": doc.id.to_string() }),
    );
    assert_eq!(r["isError"], false);
}
