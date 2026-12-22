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
    fn click_at(&self, x: f64, y: f64) -> Result<()> {
        self.log.lock().unwrap().push(format!("click_at {x},{y}"));
        Ok(())
    }
    fn press_key(&self, key: &str) -> Result<()> {
        self.log.lock().unwrap().push(format!("press {key}"));
        Ok(())
    }
    fn back(&self) -> Result<()> {
        self.log.lock().unwrap().push("back".into());
        Ok(())
    }
    fn forward(&self) -> Result<()> {
        self.log.lock().unwrap().push("forward".into());
        Ok(())
    }
    fn reload(&self) -> Result<()> {
        self.log.lock().unwrap().push("reload".into());
        Ok(())
    }
    fn run_action(&self, action: &str, input: &serde_json::Value) -> Result<serde_json::Value> {
        self.log.lock().unwrap().push(format!("action {action}"));
        Ok(json!({ "ok": true, "action": action, "input": input }))
    }
}

fn registry_with_browser() -> ToolRegistry {
    let mut registry = ToolRegistry::with_builtins();
    registry.register_browser_tools();
    registry
}

#[test]
fn unified_browser_tool_matches_electron_name_and_all_25_actions() {
    let fake = Arc::new(FakeBrowser::default());
    let mut ctx = ToolContext::global().with_browser(fake.clone());
    let registry = registry_with_browser();
    assert_eq!(registry.scope_of("browser"), Some(ToolScope::Global));

    // All 25 Electron actions work (24 Electron BROWSER_ACTIONS + source).
    let calls = [
        json!({ "action": "open", "url": "https://example.org" }),
        json!({ "action": "search", "query": "rust tauri", "kind": "web" }),
        json!({ "action": "back" }),
        json!({ "action": "forward" }),
        json!({ "action": "reload" }),
        json!({ "action": "snapshot", "interactiveOnly": true }),
        json!({ "action": "screenshot", "fullPage": true }),
        json!({ "action": "images", "minSize": 64 }),
        json!({ "action": "element", "selector": "#hero" }),
        json!({ "action": "console", "all": true }),
        json!({ "action": "download", "url": "https://example.org/a.png" }),
        json!({ "action": "click", "selector": "#cta" }),
        json!({ "action": "click", "x": 120.5, "y": 48.0 }),
        json!({ "action": "hover", "selector": "#nav" }),
        json!({ "action": "type", "selector": "#email", "text": "a@b.c", "submit": true }),
        json!({ "action": "press", "key": "Enter" }),
        json!({ "action": "scroll", "dy": 400 }),
        json!({ "action": "select", "selector": "#lang", "value": "en" }),
        json!({ "action": "drag", "x": 10, "y": 10, "toX": 100, "toY": 100 }),
        json!({ "action": "upload", "selector": "#file", "files": ["/tmp/a.png"] }),
        json!({ "action": "wait", "ms": 50 }),
        json!({ "action": "evaluate", "expression": "1+1" }),
        json!({ "action": "resize", "width": 390, "height": 844, "mobile": true }),
        json!({ "action": "tabs", "op": "new", "url": "https://example.com" }),
        json!({ "action": "cdp", "method": "Page.reload", "params": {} }),
        json!({ "action": "source" }),
    ];
    for c in calls {
        registry.call("browser", c, &mut ctx).unwrap();
    }

    // Non-Electron aliases must be rejected.
    for alias in ["navigate", "read_source", "bogus"] {
        let err = registry
            .call(
                "browser",
                json!({ "action": alias, "url": "https://example.com" }),
                &mut ctx,
            )
            .unwrap_err();
        assert!(
            matches!(err, ToolError::BadInput { .. }),
            "should reject alias {alias}"
        );
    }

    // Dangerous schemes and tauri.localhost must be rejected on open & tabs(op:new).
    for bad in [
        "javascript:alert(1)",
        "JaVaScRiPt:alert(1)",
        "file:///C:/Windows/System32",
        r"C:\Windows\System32",
        "data:text/html,<script>1</script>",
        "chrome://settings",
        "edge://settings",
        "about:blank",
        "http://tauri.localhost/",
    ] {
        let err = registry
            .call("browser", json!({ "action": "open", "url": bad }), &mut ctx)
            .unwrap_err();
        assert!(
            matches!(err, ToolError::BadInput { .. }),
            "open should reject {bad}"
        );
        let err = registry
            .call(
                "browser",
                json!({ "action": "tabs", "op": "new", "url": bad }),
                &mut ctx,
            )
            .unwrap_err();
        assert!(
            matches!(err, ToolError::BadInput { .. }),
            "tabs:new should reject {bad}"
        );
    }

    // Search uses %20 (not +)
    let log = fake.log.lock().unwrap();
    assert!(
        log.iter()
            .any(|l| l == "navigate https://www.google.com/search?q=rust%20tauri")
    );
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

#[test]
fn canvas_tools_create_inspect_update_move_duplicate_delete() {
    let registry = ToolRegistry::with_builtins();
    let mut ctx = ToolContext::new(Document::new("Stage3"));

    let frame = registry
        .call(
            "create_node",
            json!({
                "node": {
                    "type": "frame",
                    "name": "Card",
                    "width": 320,
                    "height": 200,
                    "layout": "column",
                    "gap": 8
                }
            }),
            &mut ctx,
        )
        .unwrap();
    let frame_id = frame["id"].as_str().unwrap().to_owned();

    let text = registry
        .call(
            "create_node",
            json!({
                "parent": frame_id,
                "node": {
                    "type": "text",
                    "name": "Title",
                    "text": "Hello Canvas",
                    "fontSize": 24,
                    "fontWeight": 700
                }
            }),
            &mut ctx,
        )
        .unwrap();
    let text_id = text["id"].as_str().unwrap().to_owned();

    let outline = registry
        .call("inspect", json!({ "depth": 3 }), &mut ctx)
        .unwrap();
    let outline_text = outline.as_str().unwrap();
    assert!(outline_text.contains("Card"));
    assert!(outline_text.contains("Hello Canvas"));

    registry
        .call(
            "update_node",
            json!({ "id": text_id, "patch": { "text": "Updated Title", "opacity": 0.8 } }),
            &mut ctx,
        )
        .unwrap();
    let fetched = registry
        .call("get_node", json!({ "id": text_id }), &mut ctx)
        .unwrap();
    assert_eq!(fetched["text"], "Updated Title");
    assert_eq!(fetched["opacity"], 0.8);

    let dup = registry
        .call(
            "duplicate_node",
            json!({ "id": frame_id, "dx": 40, "dy": 0 }),
            &mut ctx,
        )
        .unwrap();
    let dup_id = dup["id"].as_str().unwrap().to_owned();
    assert_ne!(dup_id, frame_id);

    registry
        .call(
            "move_node",
            json!({ "id": text_id, "parentId": dup_id, "index": 0 }),
            &mut ctx,
        )
        .unwrap();

    registry
        .call("delete_node", json!({ "id": dup_id }), &mut ctx)
        .unwrap();
    assert_ne!(ctx.inverse_ops, [] as [archa_models::Op; 0]);

    // Undo recorded inverse ops back to empty document.
    archa_models::apply_ops(ctx.document.as_mut().unwrap(), &ctx.inverse_ops).unwrap();
    assert_eq!(ctx.document.as_ref().unwrap().nodes.len(), 1);
}

#[test]
fn inspect_includes_sizing_layout_notes_and_uses_selection() {
    let registry = ToolRegistry::with_builtins();
    let mut ctx = ToolContext::new(Document::new("InspectParity"));

    let card = registry
        .call(
            "create_node",
            json!({
                "node": {
                    "type": "frame",
                    "name": "HeroCard",
                    "width": 400,
                    "height": 200,
                    "layout": "row",
                    "gap": 16,
                    "padding": { "top": 12, "right": 24, "bottom": 12, "left": 24 },
                    "align": "center",
                    "justify": "space-between",
                    "sizing": { "horizontal": "fill", "vertical": "hug" },
                    "meta": { "context": "  Keep headline short  " }
                }
            }),
            &mut ctx,
        )
        .unwrap();
    let card_id = card["id"].as_str().unwrap().to_owned();

    // Add a sibling frame that must NOT appear when selection targets HeroCard.
    registry
        .call(
            "create_node",
            json!({ "node": { "type": "frame", "name": "OtherFrame", "width": 100, "height": 100 } }),
            &mut ctx,
        )
        .unwrap();

    ctx.selection = vec![Id::parse(&card_id).unwrap()];
    let out = registry.call("inspect", json!({}), &mut ctx).unwrap();
    let text = out.as_str().unwrap();

    assert!(text.contains("HeroCard"), "got: {text}");
    assert!(!text.contains("OtherFrame"), "got: {text}");
    assert!(text.contains("size fill/hug"), "got: {text}");
    assert!(
        text.contains("row gap 16 pad 12 24 align center justify space-between"),
        "got: {text}"
    );
    assert!(text.contains("context: Keep headline short"), "got: {text}");
}
