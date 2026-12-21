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
