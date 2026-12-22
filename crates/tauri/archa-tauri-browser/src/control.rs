use std::time::Duration;

use archa_tools::{BrowserControl, Result as ToolResult, ToolError};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;

use crate::BrowserError;
use crate::cdp::{CdpTransport, dom, input, page, screenshot};

/// How long `navigate` waits for the page's `load` event before returning anyway.
const LOAD_TIMEOUT: Duration = Duration::from_secs(20);
/// A full-page screenshot is cut at this height (CSS px) so a endless page cannot produce a gigantic PNG.
pub const MAX_FULL_PAGE_HEIGHT: f64 = 8000.0;

/// The agent-facing browser over any CDP transport (WebView2 native call, debugging port, a test double).
pub struct CdpBrowser<T> {
    transport: T,
}

impl<T: CdpTransport> CdpBrowser<T> {
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    #[must_use]
    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Evaluates `expression` in the page and returns its value (awaiting promises).
    pub fn eval(&self, expression: &str) -> ToolResult<Value> {
        let reply = self.transport.send(&dom::evaluate(expression))?;
        if let Some(exception) = reply.get("exceptionDetails") {
            return Err(BrowserError::Cdp(exception.to_string()).into());
        }
        Ok(reply["result"]["value"].clone())
    }

    /// Left click at viewport CSS pixels (a trusted input event, like a real mouse).
    pub fn click_at(&self, x: f64, y: f64) -> ToolResult<()> {
        for command in input::mouse_click(x, y) {
            self.transport.send(&command)?;
        }
        Ok(())
    }

    /// Presses and releases one key (`Enter`, `Tab`, `a`, ...) on the focused element.
    pub fn press_key(&self, key: &str) -> ToolResult<()> {
        for command in input::key_press(key) {
            self.transport.send(&command)?;
        }
        Ok(())
    }

    /// Centre of the first element matching `selector`, in viewport CSS pixels (scrolled into view first).
    pub fn center_of(&self, selector: &str) -> ToolResult<(f64, f64)> {
        let sel = quoted(selector);
        let at = self.eval(&format!(
            "(() => {{ const e = document.querySelector({sel}); if (!e) return null; \
             e.scrollIntoView({{ block: 'center' }}); const r = e.getBoundingClientRect(); \
             return {{ x: r.x + r.width / 2, y: r.y + r.height / 2 }}; }})()"
        ))?;
        match (at["x"].as_f64(), at["y"].as_f64()) {
            (Some(x), Some(y)) => Ok((x, y)),
            _ => Err(ToolError::Browser(format!("no element matches {selector}"))),
        }
    }
}

fn quoted(selector: &str) -> String {
    serde_json::to_string(selector).unwrap_or_default()
}

impl<T: CdpTransport> BrowserControl for CdpBrowser<T> {
    /// Navigates and, when the transport reports events, waits for the `load` event.
    fn navigate(&self, url: &str) -> ToolResult<()> {
        let log = self.transport.events();
        self.transport.send(&page::enable())?;
        let mark = log.as_ref().map(|l| l.mark());
        let reply = self.transport.send(&page::navigate(url))?;
        if let Some(error) = reply["errorText"].as_str() {
            return Err(ToolError::Browser(format!(
                "navigation to {url} failed: {error}"
            )));
        }
        if let (Some(log), Some(mark)) = (log, mark) {
            // A same-document navigation (only the #fragment changes) never fires `load`; that is not an error.
            let _ = log.wait_after(mark, LOAD_TIMEOUT, |e| e.method == page::LOAD_EVENT);
        }
        Ok(())
    }

    fn click(&self, selector: &str) -> ToolResult<()> {
        let (x, y) = self.center_of(selector)?;
        self.click_at(x, y)
    }

    fn type_text(&self, selector: &str, text: &str) -> ToolResult<()> {
        let sel = quoted(selector);
        let focused = self.eval(&format!(
            "(() => {{ const e = document.querySelector({sel}); if (!e) return false; e.focus(); return true; }})()"
        ))?;
        if focused != Value::Bool(true) {
            return Err(ToolError::Browser(format!("no element matches {selector}")));
        }
        self.transport.send(&input::insert_text(text))?;
        Ok(())
    }

    fn screenshot(&self, full_page: bool) -> ToolResult<Vec<u8>> {
        let command = if full_page {
            let metrics = self.transport.send(&screenshot::layout_metrics())?;
            let size = &metrics["cssContentSize"];
            let width = size["width"].as_f64().unwrap_or(0.0);
            let height = size["height"]
                .as_f64()
                .unwrap_or(0.0)
                .min(MAX_FULL_PAGE_HEIGHT);
            if width > 0.0 && height > 0.0 {
                screenshot::capture_clip(width, height)
            } else {
                screenshot::capture(false)
            }
        } else {
            screenshot::capture(false)
        };
        let reply = self.transport.send(&command)?;
        let data = reply["data"]
            .as_str()
            .ok_or_else(|| ToolError::Browser("screenshot reply had no data".to_owned()))?;
        STANDARD
            .decode(data)
            .map_err(|e| ToolError::Browser(e.to_string()))
    }

    /// The page's HTML as serialised right now (`DOM.getOuterHTML` of the document element).
    fn read_source(&self) -> ToolResult<String> {
        let document = self.transport.send(&dom::get_document())?;
        let root = document["root"]["nodeId"]
            .as_i64()
            .ok_or_else(|| ToolError::Browser("DOM.getDocument had no root".to_owned()))?;
        let html = self.transport.send(&dom::outer_html(root))?;
        Ok(html["outerHTML"].as_str().unwrap_or_default().to_owned())
    }

    fn click_at(&self, x: f64, y: f64) -> ToolResult<()> {
        Self::click_at(self, x, y)
    }

    fn press_key(&self, key: &str) -> ToolResult<()> {
        Self::press_key(self, key)
    }

    fn back(&self) -> ToolResult<()> {
        let history = self.transport.send(&page::get_navigation_history())?;
        let idx = history["currentIndex"].as_i64().unwrap_or(0);
        if idx <= 0 {
            return Err(ToolError::Browser("no previous page in history".to_owned()));
        }
        let target = history["entries"]
            .as_array()
            .and_then(|arr| arr.get(usize::try_from(idx - 1).ok()?))
            .and_then(|e| e["id"].as_i64())
            .ok_or_else(|| ToolError::Browser("missing previous history entry".to_owned()))?;
        self.transport
            .send(&page::navigate_to_history_entry(target))?;
        Ok(())
    }

    fn forward(&self) -> ToolResult<()> {
        let history = self.transport.send(&page::get_navigation_history())?;
        let idx = history["currentIndex"].as_i64().unwrap_or(0);
        let next_idx = usize::try_from(idx + 1).unwrap_or(usize::MAX);
        let target = history["entries"]
            .as_array()
            .and_then(|arr| arr.get(next_idx))
            .and_then(|e| e["id"].as_i64())
            .ok_or_else(|| ToolError::Browser("no next page in history".to_owned()))?;
        self.transport
            .send(&page::navigate_to_history_entry(target))?;
        Ok(())
    }

    fn reload(&self) -> ToolResult<()> {
        self.transport.send(&page::reload())?;
        Ok(())
    }
}
