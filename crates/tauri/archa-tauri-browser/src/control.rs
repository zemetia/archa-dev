use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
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
    /// Host-side ref map (`"e1"` -> deterministic CSS selector) populated by `snapshot` and cleared on `navigate`.
    /// Stored outside the page so untrusted scripts cannot tamper with or freeze it.
    refs: Mutex<HashMap<String, String>>,
}

impl<T: CdpTransport> CdpBrowser<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            refs: Mutex::new(HashMap::new()),
        }
    }

    /// Resolves a `ref` (from the host-side snapshot map) or explicit `selector` into a CSS selector.
    pub fn resolve_selector(
        &self,
        input: &Value,
        ref_key: &str,
        sel_key: &str,
    ) -> ToolResult<String> {
        if let Some(sel) = input.get(sel_key).and_then(Value::as_str) {
            return Ok(sel.to_owned());
        }
        if let Some(r) = input.get(ref_key).and_then(Value::as_str) {
            return self
                .refs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(r)
                .cloned()
                .ok_or_else(|| {
                    ToolError::Browser(format!("unknown or stale ref `{r}` — run snapshot first"))
                });
        }
        Err(ToolError::Browser(format!(
            "target requires `{ref_key}` or `{sel_key}`"
        )))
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
    /// Clears the host-side snapshot ref map so stale refs from the previous page cannot be reused.
    fn navigate(&self, url: &str) -> ToolResult<()> {
        self.refs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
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
        // At history boundary (index 0): no-op, not an error.
        if idx <= 0 {
            return Ok(());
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
        // At history end: no-op, not an error.
        let Some(target) = history["entries"]
            .as_array()
            .and_then(|arr| arr.get(next_idx))
            .and_then(|e| e["id"].as_i64())
        else {
            return Ok(());
        };
        self.transport
            .send(&page::navigate_to_history_entry(target))?;
        Ok(())
    }

    fn reload(&self) -> ToolResult<()> {
        self.transport.send(&page::reload())?;
        Ok(())
    }

    #[allow(clippy::too_many_lines)]
    fn run_action(&self, action: &str, input: &Value) -> ToolResult<Value> {
        match action {
            "click" => {
                let (x, y) = if let (Some(x), Some(y)) = (
                    input.get("x").and_then(Value::as_f64),
                    input.get("y").and_then(Value::as_f64),
                ) {
                    (x, y)
                } else {
                    let sel = self.resolve_selector(input, "ref", "selector")?;
                    self.center_of(&sel)?
                };
                self.click_at(x, y)?;
                Ok(serde_json::json!({ "ok": true, "x": x, "y": y }))
            }
            "type" => {
                let text = input
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ToolError::Browser("type requires text".to_owned()))?;
                let sel = self.resolve_selector(input, "ref", "selector")?;
                self.type_text(&sel, text)?;
                if input.get("submit").and_then(Value::as_bool) == Some(true) {
                    self.press_key("Enter")?;
                }
                Ok(serde_json::json!({ "ok": true, "selector": sel }))
            }
            "hover" => {
                let (x, y) = if let (Some(x), Some(y)) = (
                    input.get("x").and_then(Value::as_f64),
                    input.get("y").and_then(Value::as_f64),
                ) {
                    (x, y)
                } else {
                    let sel = self.resolve_selector(input, "ref", "selector")?;
                    self.center_of(&sel)?
                };
                self.transport.send(&crate::cdp::CdpCommand {
                    method: "Input.dispatchMouseEvent",
                    params: serde_json::json!({ "type": "mouseMoved", "x": x, "y": y }),
                })?;
                Ok(serde_json::json!({ "ok": true, "x": x, "y": y }))
            }
            "scroll" => {
                let dx = input.get("dx").and_then(Value::as_f64).unwrap_or(0.0);
                let dy = input.get("dy").and_then(Value::as_f64).unwrap_or(0.0);
                if let Some(edge) = input.get("edge").and_then(Value::as_str) {
                    let expr = match edge {
                        "top" => "window.scrollTo(0, 0)",
                        "bottom" => "window.scrollTo(0, document.documentElement.scrollHeight)",
                        "left" => "window.scrollTo(0, window.scrollY)",
                        "right" => {
                            "window.scrollTo(document.documentElement.scrollWidth, window.scrollY)"
                        }
                        _ => {
                            return Err(ToolError::Browser(format!("unknown scroll edge: {edge}")));
                        }
                    };
                    self.eval(expr)?;
                } else {
                    self.eval(&format!("window.scrollBy({dx}, {dy})"))?;
                }
                Ok(serde_json::json!({ "ok": true }))
            }
            "evaluate" => {
                let expr = input
                    .get("expression")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ToolError::Browser("evaluate requires expression".to_owned()))?;
                let value = self.eval(expr)?;
                Ok(serde_json::json!({ "value": value }))
            }
            "wait" => {
                let ms = input.get("ms").and_then(Value::as_u64).unwrap_or(0);
                if ms > 0 {
                    std::thread::sleep(Duration::from_millis(ms.min(60_000)));
                }
                Ok(serde_json::json!({ "ok": true }))
            }
            "resize" => {
                if input.get("reset").and_then(Value::as_bool) == Some(true) {
                    self.transport.send(&crate::cdp::CdpCommand {
                        method: "Emulation.clearDeviceMetricsOverride",
                        params: serde_json::json!({}),
                    })?;
                    return Ok(serde_json::json!({ "ok": true, "reset": true }));
                }
                let w = input
                    .get("width")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| ToolError::Browser("resize requires width".to_owned()))?;
                let h = input
                    .get("height")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| ToolError::Browser("resize requires height".to_owned()))?;
                let mobile = input
                    .get("mobile")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                self.transport.send(&crate::cdp::CdpCommand {
                    method: "Emulation.setDeviceMetricsOverride",
                    params: serde_json::json!({
                        "width": w,
                        "height": h,
                        "deviceScaleFactor": 1,
                        "mobile": mobile
                    }),
                })?;
                Ok(serde_json::json!({ "ok": true, "width": w, "height": h, "mobile": mobile }))
            }
            "select" => {
                let sel = self.resolve_selector(input, "ref", "selector")?;
                let val = input
                    .get("value")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ToolError::Browser("select requires value".to_owned()))?;
                let ok = self.eval(&format!(
                    "(() => {{ const e = document.querySelector({}); if (!e) return false; e.value = {}; e.dispatchEvent(new Event('change', {{ bubbles: true }})); return true; }})()",
                    quoted(&sel),
                    quoted(val)
                ))?;
                if ok != Value::Bool(true) {
                    return Err(ToolError::Browser(format!("no element matches {sel}")));
                }
                Ok(serde_json::json!({ "ok": true }))
            }
            "drag" => {
                let (x1, y1) = if let (Some(x), Some(y)) = (
                    input.get("x").and_then(Value::as_f64),
                    input.get("y").and_then(Value::as_f64),
                ) {
                    (x, y)
                } else {
                    let sel = self.resolve_selector(input, "ref", "selector")?;
                    self.center_of(&sel)?
                };
                let (x2, y2) = if let (Some(x), Some(y)) = (
                    input.get("toX").and_then(Value::as_f64),
                    input.get("toY").and_then(Value::as_f64),
                ) {
                    (x, y)
                } else {
                    let sel = self.resolve_selector(input, "toRef", "toSelector")?;
                    self.center_of(&sel)?
                };
                for (kind, x, y, btn) in [
                    ("mouseMoved", x1, y1, "none"),
                    ("mousePressed", x1, y1, "left"),
                    ("mouseMoved", x2, y2, "left"),
                    ("mouseReleased", x2, y2, "left"),
                ] {
                    self.transport.send(&crate::cdp::CdpCommand {
                        method: "Input.dispatchMouseEvent",
                        params: serde_json::json!({ "type": kind, "x": x, "y": y, "button": btn, "clickCount": 1 }),
                    })?;
                }
                Ok(serde_json::json!({ "ok": true }))
            }
            "snapshot" => {
                let interactive = input
                    .get("interactiveOnly")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let expr = format!(
                    "(() => {{ const pathOf = (el) => {{ if (el.id) return '#' + CSS.escape(el.id); const parts = []; \
                     for (let cur = el; cur && cur.nodeType === 1 && cur !== document.documentElement; cur = cur.parentElement) {{ \
                     let idx = 1; for (let s = cur.previousElementSibling; s; s = s.previousElementSibling) if (s.tagName === cur.tagName) idx++; \
                     parts.unshift(cur.tagName.toLowerCase() + ':nth-of-type(' + idx + ')'); }} return parts.join(' > '); }}; \
                     const q = {}; const items = []; let n = 0; \
                     for (const el of document.querySelectorAll(q)) {{ const r = el.getBoundingClientRect(); \
                     if (r.width === 0 || r.height === 0) continue; const ref = 'e' + (++n); \
                     const label = (el.innerText || el.value || el.getAttribute('aria-label') || el.getAttribute('placeholder') || '').replace(/\\s+/g, ' ').trim().slice(0, 80); \
                     items.push({{ ref, selector: pathOf(el), tag: el.tagName.toLowerCase(), label }}); if (n >= 200) break; }} \
                     return items; }})()",
                    if interactive {
                        "'a,button,input,select,textarea,[role=button],[role=link]'"
                    } else {
                        "'a,button,input,select,textarea,h1,h2,h3,p,[role=button],[role=link]'"
                    }
                );
                let items = self.eval(&expr)?;
                let mut map = self.refs.lock().unwrap_or_else(PoisonError::into_inner);
                map.clear();
                let mut lines = Vec::new();
                if let Some(arr) = items.as_array() {
                    for item in arr {
                        if let (Some(r), Some(sel)) =
                            (item["ref"].as_str(), item["selector"].as_str())
                        {
                            map.insert(r.to_owned(), sel.to_owned());
                            let tag = item["tag"].as_str().unwrap_or("el");
                            let label = item["label"].as_str().unwrap_or("");
                            lines.push(format!("[ref={r}] <{tag}> {label}"));
                        }
                    }
                }
                Ok(serde_json::json!({ "text": lines.join("\n") }))
            }
            "element" => {
                let sel = self.resolve_selector(input, "ref", "selector")?;
                let info = self.eval(&format!(
                    "(() => {{ const e = document.querySelector({}); if (!e) return null; const r = e.getBoundingClientRect(); return {{ html: e.outerHTML.slice(0, 4000), x: r.x, y: r.y, width: r.width, height: r.height }}; }})()",
                    quoted(&sel)
                ))?;
                Ok(info)
            }
            "images" => {
                let min_size = input.get("minSize").and_then(Value::as_u64).unwrap_or(48);
                let imgs = self.eval(&format!(
                    "[...document.querySelectorAll('img')].map(i => {{ const r = i.getBoundingClientRect(); return {{ src: i.currentSrc || i.src, alt: i.alt, w: Math.round(r.width), h: Math.round(r.height), nw: i.naturalWidth, nh: i.naturalHeight }}; }}).filter(i => Math.max(i.w, i.h) >= {min_size}).slice(0, 100)"
                ))?;
                Ok(serde_json::json!({ "images": imgs }))
            }
            "console" => {
                let entries: Vec<Value> = self
                    .transport
                    .events()
                    .map(|log| {
                        log.since(0)
                            .into_iter()
                            .filter(|e| {
                                e.method == "Runtime.consoleAPICalled"
                                    || e.method == "Runtime.exceptionThrown"
                            })
                            .map(|e| serde_json::json!({ "method": e.method, "params": e.params }))
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(serde_json::json!({ "entries": entries }))
            }
            "cdp" => {
                let method = input
                    .get("method")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ToolError::Browser("cdp requires method".to_owned()))?;
                let params = input
                    .get("params")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({}));
                // Leak not allowed: cdp() takes &'static str on CdpCommand; forward via unsupported for arbitrary runtime names.
                Err(ToolError::Browser(format!(
                    "dynamic cdp method `{method}` ({params}) requires host dispatch"
                )))
            }
            "upload" | "download" | "tabs" => Err(ToolError::Browser(format!(
                "action `{action}` must be handled by the browser panel host"
            ))),
            other => Err(ToolError::Browser(format!(
                "unsupported browser action `{other}`"
            ))),
        }
    }
}
