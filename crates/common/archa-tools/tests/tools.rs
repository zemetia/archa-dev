use archa_models::{Document, Node, Rect};
use archa_tools::{ToolContext, ToolError, ToolRegistry};
use serde_json::json;

#[test]
fn list_frames_reports_frames() {
    let mut doc = Document::new("d");
    doc.frames.push(Node::frame(
        "Cover",
        Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 5.0,
        },
    ));
    let mut ctx = ToolContext::new(doc);
    let out = ToolRegistry::with_builtins()
        .call("list_frames", json!({}), &mut ctx)
        .unwrap();
    assert_eq!(out["frames"][0]["name"], "Cover");
    assert_eq!(out["frames"][0]["width"], 10.0);
}

#[test]
fn unknown_tool_is_an_error() {
    let mut ctx = ToolContext::new(Document::new("d"));
    let err = ToolRegistry::with_builtins()
        .call("nope", json!({}), &mut ctx)
        .unwrap_err();
    assert!(matches!(err, ToolError::Unknown(_)));
}

#[test]
fn registry_lists_schemas() {
    let list = ToolRegistry::with_builtins().list();
    assert_eq!(list[0].name, "list_frames");
    assert_eq!(list[0].input_schema["type"], "object");
}
