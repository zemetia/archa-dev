use std::sync::{Arc, Mutex};

use archa_core::Id;
use archa_models::{Document, Node};
use archa_tools::{BrowserControl, Result, ToolContext, ToolError, ToolRegistry, ToolScope};
use serde_json::json;

#[test]
fn list_frames_reports_frames() {
    let mut doc = Document::new("d");
    let root = doc.pages[0].root_id.clone();
    let fid = Id::new();
    doc.nodes.insert(
        fid.clone(),
        Node::frame(fid.clone(), "Cover", root.clone(), 0.0, 0.0, 10.0, 5.0),
    );
    if let Some(Node::Page(p)) = doc.nodes.get_mut(&root) {
        p.children.push(fid);
    }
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
    let frames = list.iter().find(|t| t.name == "list_frames").unwrap();
    assert_eq!(frames.input_schema["type"], "object");
    assert_eq!(frames.scope, ToolScope::Document);
    assert_eq!(frames.input_schema["properties"]["doc"]["type"], "string");
    assert!(frames.input_schema.get("required").is_none());
    assert!(
        list.iter().all(|t| !t.name.starts_with("browser_")),
        "browser tools are opt-in"
    );
}

/// Records what the agent asked the browser to do.
#[derive(Default)]
struct FakeBrowser {
    log: Mutex<Vec<String>>,
}

impl BrowserControl for FakeBrowser {
    fn navigate(&self, url: &str) -> Result<()> {
        self.log.lock().unwrap().push(format!("navigate {url}"));
        Ok(())
    }
    fn click(&self, selector: &str) -> Result<()> {
        self.log.lock().unwrap().push(format!("click {selector}"));
        Ok(())
    }
    fn type_text(&self, selector: &str, text: &str) -> Result<()> {
        self.log
            .lock()
            .unwrap()
            .push(format!("type {selector} {text}"));
        Ok(())
    }
    fn screenshot(&self, _full_page: bool) -> Result<Vec<u8>> {
        Ok(b"hi".to_vec())
    }
    fn read_source(&self) -> Result<String> {
        Ok("<html></html>".into())
    }
}

fn registry_with_browser() -> ToolRegistry {
    let mut registry = ToolRegistry::with_builtins();
    registry.register_browser_tools();
    registry
}

#[test]
fn browser_tools_drive_the_injected_browser() {
    let fake = Arc::new(FakeBrowser::default());
    let mut ctx = ToolContext::global().with_browser(fake.clone());
    let registry = registry_with_browser();
    registry
        .call(
            "browser_navigate",
            json!({ "url": "https://example.com" }),
            &mut ctx,
        )
        .unwrap();
    registry
        .call(
            "browser_type",
            json!({ "selector": "#q", "text": "hello" }),
            &mut ctx,
        )
        .unwrap();
    let shot = registry
        .call("browser_screenshot", json!({}), &mut ctx)
        .unwrap();
    assert_eq!(shot["data"], "aGk=");
    let src = registry
        .call("browser_read_source", json!({}), &mut ctx)
        .unwrap();
    assert_eq!(src["html"], "<html></html>");
    assert_eq!(
        *fake.log.lock().unwrap(),
        vec!["navigate https://example.com", "type #q hello"]
    );
}

#[test]
fn browser_tools_report_a_missing_browser_and_bad_input() {
    let registry = registry_with_browser();
    let mut ctx = ToolContext::global();
    let err = registry
        .call(
            "browser_navigate",
            json!({ "url": "https://example.com" }),
            &mut ctx,
        )
        .unwrap_err();
    assert!(matches!(err, ToolError::BrowserUnavailable));
    let err = registry
        .call("browser_click", json!({}), &mut ctx)
        .unwrap_err();
    assert!(matches!(err, ToolError::BadInput { .. }));
}

#[test]
fn global_and_document_tools_coexist() {
    let registry = registry_with_browser();
    assert_eq!(registry.scope_of("list_frames"), Some(ToolScope::Document));
    assert_eq!(
        registry.scope_of("browser_navigate"),
        Some(ToolScope::Global)
    );
    assert_eq!(registry.scope_of("nope"), None);

    let list = registry.list();
    let nav = list.iter().find(|t| t.name == "browser_navigate").unwrap();
    assert!(nav.input_schema["properties"].get("doc").is_none());
    assert_eq!(nav.input_schema["required"], json!(["url"]));

    // a document tool without a document is a clear error; a global tool needs none
    let err = registry
        .call("list_frames", json!({}), &mut ToolContext::global())
        .unwrap_err();
    assert!(matches!(err, ToolError::NeedsDocument));
}
