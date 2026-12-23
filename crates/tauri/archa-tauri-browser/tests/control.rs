use archa_tauri_browser::cdp::{CdpCommand, CdpTransport};
use archa_tauri_browser::{BrowserError, CdpBrowser};
use archa_tools::{BrowserControl, ToolError};
use serde_json::{Value, json};

/// Answers every command with the same canned reply.
struct Scripted(Value);

impl Scripted {
    fn new(reply: Value) -> Self {
        Self(reply)
    }
}

impl CdpTransport for Scripted {
    fn send(&self, _command: &CdpCommand) -> Result<Value, BrowserError> {
        Ok(self.0.clone())
    }
}

#[test]
fn navigate_sends_page_navigate() {
    let browser = CdpBrowser::new(Scripted::new(json!({})));
    browser.navigate("https://example.com").unwrap();
}

#[test]
fn click_finds_the_element_then_presses_and_releases() {
    let browser = CdpBrowser::new(Scripted::new(
        json!({ "result": { "value": { "x": 5.0, "y": 6.0 } } }),
    ));
    browser.click("#go").unwrap();
}

#[test]
fn click_on_a_missing_element_is_an_error() {
    let browser = CdpBrowser::new(Scripted::new(json!({ "result": { "value": null } })));
    assert!(matches!(browser.click("#nope"), Err(ToolError::Browser(_))));
}

#[test]
fn screenshot_decodes_the_base64_payload() {
    let browser = CdpBrowser::new(Scripted::new(json!({ "data": "aGk=" })));
    assert_eq!(browser.screenshot(false).unwrap(), b"hi");
}

/// Answers `DOM.getDocument` and `DOM.getOuterHTML` like a real page would.
struct Dom;

impl CdpTransport for Dom {
    fn send(&self, command: &CdpCommand) -> Result<Value, BrowserError> {
        Ok(match command.method {
            "DOM.getDocument" => json!({ "root": { "nodeId": 1 } }),
            "DOM.getOuterHTML" => json!({ "outerHTML": "<html></html>" }),
            _ => json!({}),
        })
    }
}

#[test]
fn read_source_returns_the_html_string() {
    assert_eq!(CdpBrowser::new(Dom).read_source().unwrap(), "<html></html>");
}

#[test]
fn page_exceptions_become_tool_errors() {
    let browser = CdpBrowser::new(Scripted::new(
        json!({ "exceptionDetails": { "text": "boom" } }),
    ));
    assert!(matches!(browser.eval("1"), Err(ToolError::Browser(_))));
}

struct SnapshotAndClick;

impl CdpTransport for SnapshotAndClick {
    fn send(&self, command: &CdpCommand) -> Result<Value, BrowserError> {
        Ok(match command.method {
            "Runtime.evaluate" => {
                let expr = command.params["expression"].as_str().unwrap_or("");
                if expr.contains("pathOf") {
                    json!({
                        "result": {
                            "value": [
                                { "ref": "e1", "selector": "#cta", "tag": "button", "label": "Buy" }
                            ]
                        }
                    })
                } else if expr.contains("tagName.toLowerCase()") {
                    json!({ "result": { "value": { "tag": "button", "label": "Buy" } } })
                } else if expr.contains("#cta") {
                    json!({ "result": { "value": { "x": 10.0, "y": 20.0 } } })
                } else {
                    json!({ "result": { "value": null } })
                }
            }
            _ => json!({}),
        })
    }
}

#[test]
fn snapshot_stores_host_side_refs_usable_by_actions_and_cleared_on_navigate() {
    let browser = CdpBrowser::new(SnapshotAndClick);
    let snap = browser.run_action("snapshot", &json!({})).unwrap();
    assert_eq!(snap["text"], "[ref=e1] <button> Buy");

    // `click` and `hover` resolve host-side ref `e1` -> `#cta`.
    browser
        .run_action("click", &json!({ "ref": "e1" }))
        .unwrap();
    browser
        .run_action("hover", &json!({ "ref": "e1" }))
        .unwrap();

    // Unknown ref fails clearly.
    assert!(matches!(
        browser.run_action("click", &json!({ "ref": "e999" })),
        Err(ToolError::Browser(_))
    ));

    // Navigating clears refs so stale refs cannot be reused.
    browser.navigate("https://example.com").unwrap();
    assert!(matches!(
        browser.run_action("click", &json!({ "ref": "e1" })),
        Err(ToolError::Browser(_))
    ));
}

/// Full fake CDP transport simulating a page with form controls, drag targets, stylesheets, scripts, and events.
struct RichPage {
    events: std::sync::Arc<archa_tauri_browser::EventLog>,
    log: std::sync::Mutex<Vec<(String, Value)>>,
    history_index: i64,
    mismatched_tag: std::sync::atomic::AtomicBool,
    mismatched_label: std::sync::atomic::AtomicBool,
    fail_verify_eval: std::sync::atomic::AtomicBool,
}

impl RichPage {
    fn new() -> Self {
        Self {
            events: std::sync::Arc::new(archa_tauri_browser::EventLog::default()),
            log: std::sync::Mutex::new(Vec::new()),
            history_index: 1,
            mismatched_tag: std::sync::atomic::AtomicBool::new(false),
            mismatched_label: std::sync::atomic::AtomicBool::new(false),
            fail_verify_eval: std::sync::atomic::AtomicBool::new(false),
        }
    }
}

impl CdpTransport for RichPage {
    fn send(&self, command: &CdpCommand) -> Result<Value, BrowserError> {
        self.log
            .lock()
            .unwrap()
            .push((command.method.to_owned(), command.params.clone()));
        Ok(match command.method {
            "Page.getNavigationHistory" => json!({
                "currentIndex": self.history_index,
                "entries": [
                    { "id": 10, "url": "https://prev.example" },
                    { "id": 11, "url": "https://curr.example" },
                    { "id": 12, "url": "https://next.example" }
                ]
            }),
            "DOM.getDocument" => json!({ "root": { "nodeId": 1 } }),
            "DOM.getOuterHTML" => {
                json!({ "outerHTML": "<!doctype html><html><body>hi</body></html>" })
            }
            "Page.captureScreenshot" => json!({ "data": "iVBORw0KGgo=" }),
            "Runtime.evaluate" => {
                let expr = command.params["expression"].as_str().unwrap_or("");
                let return_by_value = command.params["returnByValue"].as_bool().unwrap_or(true);
                if !return_by_value {
                    return Ok(json!({ "result": { "objectId": "obj-file-input" } }));
                }
                if expr.contains("pathOf") {
                    json!({
                        "result": {
                            "value": [
                                { "ref": "e1", "selector": "#email", "tag": "input", "label": "Email" },
                                { "ref": "e2", "selector": "#country", "tag": "select", "label": "Country" },
                                { "ref": "e3", "selector": "#card", "tag": "div", "label": "Card" },
                                { "ref": "e4", "selector": "#dropzone", "tag": "div", "label": "Drop" },
                                { "ref": "e5", "selector": "#avatar", "tag": "input", "label": "Avatar" }
                            ]
                        }
                    })
                } else if expr.contains("tagName.toLowerCase()") {
                    if self
                        .fail_verify_eval
                        .load(std::sync::atomic::Ordering::SeqCst)
                    {
                        return Ok(json!({ "exceptionDetails": { "text": "eval failed" } }));
                    }
                    let tag = if self
                        .mismatched_tag
                        .load(std::sync::atomic::Ordering::SeqCst)
                    {
                        "span"
                    } else if expr.contains("#email") || expr.contains("#avatar") {
                        "input"
                    } else if expr.contains("#country") {
                        "select"
                    } else {
                        "div"
                    };
                    let label = if self
                        .mismatched_label
                        .load(std::sync::atomic::Ordering::SeqCst)
                    {
                        "Delete account"
                    } else if expr.contains("#email") {
                        "Email"
                    } else if expr.contains("#country") {
                        "Country"
                    } else if expr.contains("#card") {
                        "Card"
                    } else if expr.contains("#dropzone") {
                        "Drop"
                    } else {
                        "Avatar"
                    };
                    json!({ "result": { "value": { "tag": tag, "label": label } } })
                } else if expr.contains(".focus()") || expr.contains("new Event('change'") {
                    json!({ "result": { "value": true } })
                } else if expr.contains("getBoundingClientRect") && expr.contains("outerHTML") {
                    json!({
                        "result": {
                            "value": { "html": "<input id=\"email\">", "x": 10, "y": 20, "width": 200, "height": 40 }
                        }
                    })
                } else if expr.contains("scrollIntoView") {
                    let y = if expr.contains("#dropzone") {
                        300.0
                    } else {
                        50.0
                    };
                    json!({ "result": { "value": { "x": 100.0, "y": y } } })
                } else if expr.contains("cssRules") {
                    json!({ "result": { "value": "/* <style> */\nbody { color: black; }" } })
                } else if expr.contains("script") {
                    json!({ "result": { "value": "// inline <script>\nconsole.log(1);" } })
                } else if expr.contains("scrollX") {
                    json!({ "result": { "value": { "x": 0.0, "y": 0.0, "width": 100.0, "height": 100.0 } } })
                } else {
                    json!({ "result": { "value": null } })
                }
            }
            _ => json!({}),
        })
    }

    fn send_dynamic(&self, method: &str, params: &Value) -> Result<Value, BrowserError> {
        self.log
            .lock()
            .unwrap()
            .push((format!("dynamic:{method}"), params.clone()));
        if method == "DOM.getDocument" {
            return Ok(json!({ "root": { "nodeId": 42 } }));
        }
        Ok(json!({ "ok": true, "method": method }))
    }

    fn events(&self) -> Option<std::sync::Arc<archa_tauri_browser::EventLog>> {
        Some(std::sync::Arc::clone(&self.events))
    }
}

#[test]
fn type_select_drag_to_ref_and_element_use_host_refs_and_verify_tags() {
    let browser = CdpBrowser::new(RichPage::new());
    browser.run_action("snapshot", &json!({})).unwrap();

    // type with ref + submit
    browser
        .run_action(
            "type",
            &json!({ "ref": "e1", "text": "hello@archa.dev", "submit": true }),
        )
        .unwrap();

    // select with ref
    browser
        .run_action("select", &json!({ "ref": "e2", "value": "ID" }))
        .unwrap();

    // drag from ref e3 -> toRef e4
    browser
        .run_action("drag", &json!({ "ref": "e3", "toRef": "e4" }))
        .unwrap();

    // element with ref
    let el = browser
        .run_action("element", &json!({ "ref": "e1" }))
        .unwrap();
    assert_eq!(el["html"], "<input id=\"email\">");

    // Stale ref tag mismatch must fail clearly.
    browser
        .transport()
        .mismatched_tag
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let err = browser
        .run_action("element", &json!({ "ref": "e1" }))
        .unwrap_err();
    assert!(matches!(err, ToolError::Browser(msg) if msg.contains("stale ref")));

    // Stale ref label mismatch must fail clearly.
    browser
        .transport()
        .mismatched_tag
        .store(false, std::sync::atomic::Ordering::SeqCst);
    browser
        .transport()
        .mismatched_label
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let err = browser
        .run_action("element", &json!({ "ref": "e1" }))
        .unwrap_err();
    assert!(matches!(err, ToolError::Browser(msg) if msg.contains("expected label")));

    // Verification eval failure must fail-closed (never silently proceed).
    browser
        .transport()
        .mismatched_label
        .store(false, std::sync::atomic::Ordering::SeqCst);
    browser
        .transport()
        .fail_verify_eval
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let err = browser
        .run_action("element", &json!({ "ref": "e1" }))
        .unwrap_err();
    assert!(matches!(err, ToolError::Browser(msg) if msg.contains("fail-closed")));
}

#[test]
fn back_forward_and_reload_clear_snapshot_refs() {
    let browser = CdpBrowser::new(RichPage::new());

    browser.run_action("snapshot", &json!({})).unwrap();
    browser.back().unwrap();
    assert!(matches!(
        browser.run_action("click", &json!({ "ref": "e1" })),
        Err(ToolError::Browser(_))
    ));

    browser.run_action("snapshot", &json!({})).unwrap();
    browser.forward().unwrap();
    assert!(matches!(
        browser.run_action("click", &json!({ "ref": "e1" })),
        Err(ToolError::Browser(_))
    ));

    browser.run_action("snapshot", &json!({})).unwrap();
    browser.reload().unwrap();
    assert!(matches!(
        browser.run_action("click", &json!({ "ref": "e1" })),
        Err(ToolError::Browser(_))
    ));
}

#[test]
fn upload_validates_files_and_dispatches_set_file_input_files() {
    let browser = CdpBrowser::new(RichPage::new());
    let dir = tempfile::tempdir().unwrap();
    let file_path = dir.path().join("photo.png");
    std::fs::write(&file_path, b"\x89PNG\r\n\x1a\n").unwrap();

    browser.run_action("snapshot", &json!({})).unwrap();
    let ok = browser
        .run_action(
            "upload",
            &json!({ "ref": "e5", "files": [file_path.to_str().unwrap()] }),
        )
        .unwrap();
    assert_eq!(ok["ok"], true);
    assert_eq!(ok["count"], 1);
    assert!(
        browser
            .transport()
            .log
            .lock()
            .unwrap()
            .iter()
            .any(|(m, _)| m == "DOM.setFileInputFiles")
    );

    // Rejects missing files, relative paths, directories, empty list, and >20 files.
    assert!(
        browser
            .run_action(
                "upload",
                &json!({ "selector": "#avatar", "files": ["relative.png"] })
            )
            .is_err()
    );
    assert!(
        browser
            .run_action(
                "upload",
                &json!({ "selector": "#avatar", "files": [dir.path().to_str().unwrap()] })
            )
            .is_err()
    );
    assert!(
        browser
            .run_action("upload", &json!({ "selector": "#avatar", "files": [] }))
            .is_err()
    );
    let too_many: Vec<&str> = vec![file_path.to_str().unwrap(); 21];
    assert!(
        browser
            .run_action(
                "upload",
                &json!({ "selector": "#avatar", "files": too_many })
            )
            .is_err()
    );
}

#[test]
fn dynamic_cdp_enforces_allowlist() {
    let browser = CdpBrowser::new(RichPage::new());
    let allowed = browser
        .run_action("cdp", &json!({ "method": "DOM.getDocument", "params": {} }))
        .unwrap();
    assert_eq!(allowed["result"]["root"]["nodeId"], 42);

    for denied in [
        "Page.navigate",
        "Page.setDownloadBehavior",
        "Page.setBypassCSP",
        "Page.addScriptToEvaluateOnNewDocument",
        "Page.printToPDF",
        "Runtime.evaluate",
        "Runtime.callFunctionOn",
        "Network.getCookies",
        "Network.getAllCookies",
        "Network.setExtraHTTPHeaders",
        "Target.setAutoAttach",
        "Target.getTargets",
        "Emulation.setUserAgentOverride",
        "Browser.close",
        "Browser.crash",
        "SystemInfo.getInfo",
        "Fetch.enable",
        "",
    ] {
        assert!(
            browser
                .run_action("cdp", &json!({ "method": denied, "params": {} }))
                .is_err(),
            "should reject cdp method: {denied}"
        );
    }
}

#[test]
fn source_supports_dom_css_js_network_and_pagination() {
    let page = RichPage::new();
    page.events.push(archa_tauri_browser::CdpEvent {
        method: "Network.requestWillBeSent".to_owned(),
        params: json!({ "request": { "url": "https://example.com/app.js" } }),
        session_id: None,
    });
    let browser = CdpBrowser::new(page);

    let dom = browser
        .run_action("source", &json!({ "what": "dom" }))
        .unwrap();
    assert_eq!(dom["what"], "dom");
    assert!(dom["html"].as_str().unwrap().contains("<!doctype html>"));

    let sliced = browser
        .run_action("source", &json!({ "what": "dom", "offset": 10 }))
        .unwrap();
    assert_eq!(sliced["offset"], 10);
    assert!(sliced["html"].as_str().unwrap().starts_with("html>"));

    let css = browser
        .run_action("source", &json!({ "what": "css" }))
        .unwrap();
    assert!(
        css["html"]
            .as_str()
            .unwrap()
            .contains("body { color: black; }")
    );

    let js = browser
        .run_action("source", &json!({ "what": "js" }))
        .unwrap();
    assert!(js["html"].as_str().unwrap().contains("console.log(1);"));

    let net = browser
        .run_action("source", &json!({ "what": "network" }))
        .unwrap();
    assert!(
        net["html"]
            .as_str()
            .unwrap()
            .contains("STATUS  SIZE    MIME")
    );
    assert!(
        net["html"]
            .as_str()
            .unwrap()
            .contains("https://example.com/app.js")
    );
    assert_eq!(net["entries"][0]["url"], "https://example.com/app.js");

    assert!(
        browser
            .run_action("source", &json!({ "what": "bogus" }))
            .is_err()
    );
}

#[test]
fn download_saves_data_url_and_capture_safely_and_blocks_bad_urls() {
    let dir = tempfile::tempdir().unwrap();
    let browser = CdpBrowser::new(RichPage::new());
    browser.set_downloads_dir(dir.path().to_path_buf());

    // Valid PNG data URL saved twice without overwriting.
    let data_url = "data:image/png;base64,iVBORw0KGgo=";
    let r1 = browser
        .run_action("download", &json!({ "url": data_url }))
        .unwrap();
    let r2 = browser
        .run_action("download", &json!({ "url": data_url }))
        .unwrap();
    assert_ne!(r1["path"], r2["path"]);
    assert!(std::path::Path::new(r1["path"].as_str().unwrap()).exists());
    assert!(std::path::Path::new(r2["path"].as_str().unwrap()).exists());

    // capture: true screenshots target element
    let cap = browser
        .run_action("download", &json!({ "selector": "#hero", "capture": true }))
        .unwrap();
    assert_eq!(cap["mime"], "image/png");
    assert!(std::path::Path::new(cap["path"].as_str().unwrap()).exists());

    // Blocked metadata / scheme URLs fail cleanly.
    for bad in [
        "http://169.254.169.254/latest/meta-data/",
        "http://[64:ff9b::a9fe:a9fe]/",
        "http://[::a9fe:a9fe]/",
        "file:///etc/passwd",
        "javascript:alert(1)",
    ] {
        assert!(
            browser
                .run_action("download", &json!({ "url": bad }))
                .is_err(),
            "download should reject {bad}"
        );
    }
}
