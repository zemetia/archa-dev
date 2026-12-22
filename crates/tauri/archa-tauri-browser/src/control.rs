use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use archa_tools::{BrowserControl, Result as ToolResult, ToolError};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;

use crate::BrowserError;
use crate::cdp::{CdpCommand, CdpTransport, dom, input, is_allowed_cdp_method, page, screenshot};
use crate::download;

/// How long `navigate` waits for the page's `load` event before returning anyway.
const LOAD_TIMEOUT: Duration = Duration::from_secs(20);
/// A full-page screenshot is cut at this height (CSS px) so a endless page cannot produce a gigantic PNG.
pub const MAX_FULL_PAGE_HEIGHT: f64 = 8000.0;
/// Maximum characters returned per `source` page.
const SOURCE_PAGE_CHARS: usize = 50_000;
/// Maximum characters returned for dynamic `cdp` JSON replies (matches Electron `browser.ts`).
const CDP_MAX_CHARS: usize = 20_000;
/// Maximum number of files accepted by a single `upload` call (matches Electron Zod `.max(20)`).
const MAX_UPLOAD_FILES: usize = 20;
/// Maximum size per uploaded file (50 MiB).
const MAX_UPLOAD_FILE_BYTES: u64 = 50 * 1024 * 1024;
/// Maximum total size across all files in one `upload` call (100 MiB).
const MAX_UPLOAD_TOTAL_BYTES: u64 = 100 * 1024 * 1024;

#[derive(Clone, Debug)]
struct RefEntry {
    selector: String,
    tag: String,
    label: String,
}

/// The agent-facing browser over any CDP transport (WebView2 native call, debugging port, a test double).
pub struct CdpBrowser<T> {
    transport: T,
    /// Host-side ref map (`"e1"` -> selector + expected tag/label) populated by `snapshot` and cleared on any navigation.
    /// Stored outside the page so untrusted scripts cannot tamper with or freeze it.
    refs: Mutex<HashMap<String, RefEntry>>,
    downloads_dir: Mutex<PathBuf>,
}

impl<T: CdpTransport> CdpBrowser<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            refs: Mutex::new(HashMap::new()),
            downloads_dir: Mutex::new(std::env::temp_dir().join("archa-downloads")),
        }
    }

    /// Sets the default directory used by `download` when no explicit `path` argument is passed.
    pub fn set_downloads_dir(&self, dir: PathBuf) {
        *self
            .downloads_dir
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = dir;
    }

    /// Clears the host-side snapshot ref map (called on navigate, back, forward, reload, and native navigation events).
    pub fn clear_refs(&self) {
        self.refs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// Resolves a `ref` (from the host-side snapshot map, verifying tag matches when known) or explicit `selector`.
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
            let entry = self
                .refs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(r)
                .cloned()
                .ok_or_else(|| {
                    ToolError::Browser(format!("unknown or stale ref `{r}` — run snapshot first"))
                })?;
            // Fail-closed verification that the element still exists and its tag/label match snapshot.
            if !entry.tag.is_empty() {
                let sel_q = quoted(&entry.selector);
                let actual = self
                    .eval(&format!(
                        "(() => {{ const e = document.querySelector({sel_q}); if (!e) return null; \
                         const label = (e.innerText || e.value || e.getAttribute('aria-label') || e.getAttribute('placeholder') || '').replace(/\\s+/g, ' ').trim().slice(0, 80); \
                         return {{ tag: e.tagName.toLowerCase(), label }}; }})()"
                    ))
                    .map_err(|e| {
                        ToolError::Browser(format!(
                            "failed to verify ref `{r}` before action (fail-closed): {e}"
                        ))
                    })?;
                if actual.is_null() {
                    return Err(ToolError::Browser(format!(
                        "stale ref `{r}`: element no longer exists — run snapshot again"
                    )));
                }
                let actual_tag = actual["tag"]
                    .as_str()
                    .or_else(|| actual.as_str())
                    .ok_or_else(|| {
                        ToolError::Browser(format!(
                            "failed to verify ref `{r}` tag (fail-closed) — run snapshot again"
                        ))
                    })?;
                if actual_tag != entry.tag {
                    return Err(ToolError::Browser(format!(
                        "stale ref `{r}`: expected <{}> ({}) but found <{actual_tag}> — run snapshot again",
                        entry.tag, entry.label
                    )));
                }
                if !entry.label.is_empty()
                    && let Some(actual_label) = actual["label"].as_str()
                    && !actual_label.is_empty()
                    && actual_label != entry.label
                {
                    return Err(ToolError::Browser(format!(
                        "stale ref `{r}`: expected label \"{}\" but found \"{actual_label}\" — run snapshot again",
                        entry.label
                    )));
                }
            }
            return Ok(entry.selector);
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
        self.clear_refs();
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
        self.clear_refs();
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
        self.clear_refs();
        self.transport
            .send(&page::navigate_to_history_entry(target))?;
        Ok(())
    }

    fn reload(&self) -> ToolResult<()> {
        self.clear_refs();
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
                            let tag = item["tag"].as_str().unwrap_or("el").to_owned();
                            let label = item["label"].as_str().unwrap_or("").to_owned();
                            map.insert(
                                r.to_owned(),
                                RefEntry {
                                    selector: sel.to_owned(),
                                    tag: tag.clone(),
                                    label: label.clone(),
                                },
                            );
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
            "upload" => {
                let sel = self.resolve_selector(input, "ref", "selector")?;
                let files: Vec<String> = input
                    .get("files")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(ToOwned::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                if files.is_empty() {
                    return Err(ToolError::Browser(
                        "upload requires a non-empty `files` array of absolute paths".to_owned(),
                    ));
                }
                if files.len() > MAX_UPLOAD_FILES {
                    return Err(ToolError::Browser(format!(
                        "upload accepts at most {MAX_UPLOAD_FILES} files per call"
                    )));
                }
                let mut total_bytes = 0_u64;
                for f in &files {
                    let p = Path::new(f);
                    if !p.is_absolute() || !p.exists() || !p.is_file() {
                        return Err(ToolError::Browser(format!(
                            "files must be existing absolute file paths: {f}"
                        )));
                    }
                    let meta = std::fs::metadata(p).map_err(|e| {
                        ToolError::Browser(format!("cannot stat upload file {f}: {e}"))
                    })?;
                    if meta.len() > MAX_UPLOAD_FILE_BYTES {
                        return Err(ToolError::Browser(format!(
                            "upload file {f} exceeds {} MB limit",
                            MAX_UPLOAD_FILE_BYTES / (1024 * 1024)
                        )));
                    }
                    total_bytes = total_bytes.saturating_add(meta.len());
                    if total_bytes > MAX_UPLOAD_TOTAL_BYTES {
                        return Err(ToolError::Browser(format!(
                            "total upload size exceeds {} MB limit",
                            MAX_UPLOAD_TOTAL_BYTES / (1024 * 1024)
                        )));
                    }
                }
                let eval_reply = self.transport.send(&CdpCommand {
                    method: "Runtime.evaluate",
                    params: serde_json::json!({
                        "expression": format!("document.querySelector({})", quoted(&sel)),
                        "returnByValue": false
                    }),
                })?;
                if let Some(ex) = eval_reply.get("exceptionDetails") {
                    return Err(ToolError::Browser(format!("upload target failed: {ex}")));
                }
                let object_id = eval_reply["result"]["objectId"]
                    .as_str()
                    .ok_or_else(|| ToolError::Browser(format!("no file input matches {sel}")))?;
                self.transport.send(&CdpCommand {
                    method: "DOM.setFileInputFiles",
                    params: serde_json::json!({
                        "files": files,
                        "objectId": object_id
                    }),
                })?;
                Ok(serde_json::json!({
                    "ok": true,
                    "count": files.len(),
                    "text": format!("Attached {} file(s).", files.len())
                }))
            }
            "download" => {
                let default_dir = self
                    .downloads_dir
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                let dest = input.get("path").and_then(Value::as_str);
                let capture = input
                    .get("capture")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);

                let (bytes, declared_mime, source) = if capture {
                    let sel = self.resolve_selector(input, "ref", "selector")?;
                    let rect = self.eval(&format!(
                        "(() => {{ const e = document.querySelector({}); if (!e) return null; const r = e.getBoundingClientRect(); return {{ x: r.left + scrollX, y: r.top + scrollY, width: r.width, height: r.height }}; }})()",
                        quoted(&sel)
                    ))?;
                    let (Some(x), Some(y), Some(w), Some(h)) = (
                        rect["x"].as_f64(),
                        rect["y"].as_f64(),
                        rect["width"].as_f64(),
                        rect["height"].as_f64(),
                    ) else {
                        return Err(ToolError::Browser(format!(
                            "download capture target not found: {sel}"
                        )));
                    };
                    if w < 1.0 || h < 1.0 {
                        return Err(ToolError::Browser(format!(
                            "download capture target has no size: {sel}"
                        )));
                    }
                    let shot = self.transport.send(&CdpCommand {
                        method: "Page.captureScreenshot",
                        params: serde_json::json!({
                            "format": "png",
                            "fromSurface": true,
                            "captureBeyondViewport": true,
                            "clip": { "x": x, "y": y, "width": w, "height": h, "scale": 1 }
                        }),
                    })?;
                    let data = shot["data"].as_str().ok_or_else(|| {
                        ToolError::Browser("screenshot reply had no data".to_owned())
                    })?;
                    let png = STANDARD
                        .decode(data)
                        .map_err(|e| ToolError::Browser(e.to_string()))?;
                    (png, "image/png".to_owned(), format!("screenshot of {sel}"))
                } else {
                    let src = if let Some(url) = input.get("url").and_then(Value::as_str) {
                        url.trim().to_owned()
                    } else {
                        let sel = self.resolve_selector(input, "ref", "selector")?;
                        let found = self.eval(&format!(
                            "(() => {{ const e = document.querySelector({}); if (!e) return ''; const t = e.tagName.toLowerCase(); if (t === 'img') return e.currentSrc || e.src || ''; if (t === 'video') return e.poster || ''; const img = e.querySelector('img'); if (img) return img.currentSrc || img.src || ''; const m = /url\\([\"']?([^\"')]+)[\"']?\\)/.exec(getComputedStyle(e).backgroundImage || ''); return m ? new URL(m[1], location.href).href : ''; }})()",
                            quoted(&sel)
                        ))?;
                        found.as_str().unwrap_or("").to_owned()
                    };
                    if src.is_empty() {
                        return Err(ToolError::Browser(
                            "download target has no image URL — use capture: true to screenshot it"
                                .to_owned(),
                        ));
                    }
                    if src.starts_with("data:") {
                        let (data, mime) =
                            download::decode_data_url(&src, download::MAX_DOWNLOAD_BYTES)
                                .map_err(ToolError::Browser)?;
                        (data, mime, "inline data: URL".to_owned())
                    } else {
                        let referer = self
                            .eval("location.href")
                            .ok()
                            .and_then(|v| v.as_str().map(ToOwned::to_owned));
                        download::fetch_url_bytes(
                            &src,
                            download::MAX_DOWNLOAD_BYTES,
                            "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8",
                            referer.as_deref(),
                        )
                        .map_err(ToolError::Browser)?
                    }
                };

                let (saved_path, mime) =
                    download::save_image_bytes(&bytes, &declared_mime, &source, &default_dir, dest)
                        .map_err(ToolError::Browser)?;
                let path_str = saved_path.to_string_lossy().into_owned();
                Ok(serde_json::json!({
                    "ok": true,
                    "path": path_str,
                    "mime": mime,
                    "bytes": bytes.len(),
                    "source": source,
                    "text": format!("Saved {path_str}\n{mime} · {} KB · from {source}", bytes.len() / 1024)
                }))
            }
            "source" => {
                let what = input.get("what").and_then(Value::as_str).unwrap_or("dom");
                let offset = input
                    .get("offset")
                    .and_then(Value::as_u64)
                    .and_then(|n| usize::try_from(n).ok())
                    .unwrap_or(0);
                let (content, extra) = match what {
                    "dom" => (self.read_source()?, serde_json::json!({})),
                    "raw" => {
                        let href = self
                            .eval("location.href")?
                            .as_str()
                            .unwrap_or("")
                            .to_owned();
                        if href.is_empty() || href == "about:blank" {
                            return Err(ToolError::Browser(
                                "source raw requires an active http(s) page URL (note: fetches anonymously without WebView2 cookies)".to_owned(),
                            ));
                        }
                        let (bytes, _ct, _final_url) = download::fetch_url_bytes(
                            &href,
                            download::MAX_RAW_SOURCE_BYTES,
                            "text/html,application/xhtml+xml;q=0.9,*/*;q=0.8",
                            None,
                        )
                        .map_err(|e| {
                            ToolError::Browser(format!(
                                "source raw anonymous fetch failed (WebView2 cookie jar is not shared): {e}"
                            ))
                        })?;
                        (
                            String::from_utf8_lossy(&bytes).into_owned(),
                            serde_json::json!({ "anonymous": true }),
                        )
                    }
                    "css" => {
                        if let Some(target_url) = input.get("url").and_then(Value::as_str) {
                            let (bytes, _ct, final_url) = download::fetch_url_bytes(
                                target_url,
                                download::MAX_RAW_SOURCE_BYTES,
                                "text/css,*/*;q=0.1",
                                None,
                            )
                            .map_err(ToolError::Browser)?;
                            (
                                String::from_utf8_lossy(&bytes).into_owned(),
                                serde_json::json!({ "url": final_url, "anonymous": true }),
                            )
                        } else {
                            let val = self.eval(
                                "(() => { const sheets = []; const parts = []; \
                                 for (const s of document.querySelectorAll('style')) parts.push('/* <style> */\\n' + (s.textContent || '')); \
                                 for (const l of document.querySelectorAll('link[rel~=\"stylesheet\"]')) { \
                                   const href = l.href || ''; sheets.push({ url: href }); \
                                   let rules = ''; try { const sheet = l.sheet; if (sheet && sheet.cssRules) rules = [...sheet.cssRules].slice(0, 500).map(r => r.cssText).join('\\n'); } catch {} \
                                   parts.push('/* <link> ' + href + ' */\\n' + rules); } \
                                 return { sheets, text: parts.join('\\n\\n') }; })()",
                            )?;
                            if let Some(text) = val.as_str() {
                                (text.to_owned(), serde_json::json!({ "sheets": [] }))
                            } else {
                                (
                                    val["text"].as_str().unwrap_or("").to_owned(),
                                    serde_json::json!({ "sheets": val["sheets"].clone() }),
                                )
                            }
                        }
                    }
                    "js" => {
                        if let Some(target_url) = input.get("url").and_then(Value::as_str) {
                            let (bytes, _ct, final_url) = download::fetch_url_bytes(
                                target_url,
                                download::MAX_RAW_SOURCE_BYTES,
                                "text/javascript,application/javascript,*/*;q=0.1",
                                None,
                            )
                            .map_err(ToolError::Browser)?;
                            (
                                String::from_utf8_lossy(&bytes).into_owned(),
                                serde_json::json!({ "url": final_url, "anonymous": true }),
                            )
                        } else {
                            let val = self.eval(
                                "(() => { const scripts = []; const parts = []; \
                                 for (const s of document.querySelectorAll('script')) { \
                                   if (s.src) { scripts.push({ url: s.src, inline: false }); parts.push('// <script src=\"' + s.src + '\">'); } \
                                   else if (s.textContent && s.textContent.trim()) { scripts.push({ url: null, inline: true, bytes: s.textContent.length }); parts.push('// inline <script>\\n' + s.textContent); } } \
                                 return { scripts, text: parts.join('\\n\\n') }; })()",
                            )?;
                            if let Some(text) = val.as_str() {
                                (text.to_owned(), serde_json::json!({ "scripts": [] }))
                            } else {
                                (
                                    val["text"].as_str().unwrap_or("").to_owned(),
                                    serde_json::json!({ "scripts": val["scripts"].clone() }),
                                )
                            }
                        }
                    }
                    "network" => {
                        let _ = self
                            .transport
                            .send_dynamic("Network.enable", &serde_json::json!({}));
                        let mut rows =
                            vec!["STATUS  SIZE    MIME                      URL".to_owned()];
                        let mut entries = Vec::new();
                        if let Some(log) = self.transport.events() {
                            for e in log.since(0) {
                                if e.method == "Network.responseReceived" {
                                    let resp = &e.params["response"];
                                    let status = resp["status"].as_i64().unwrap_or(0);
                                    let size = resp["encodedDataLength"].as_i64().unwrap_or(0);
                                    let mime = resp["mimeType"].as_str().unwrap_or("-");
                                    let url = resp["url"].as_str().unwrap_or("-");
                                    rows.push(format!("{status:<6}  {size:<6}  {mime:<24}  {url}"));
                                    entries.push(serde_json::json!({
                                        "status": status, "size": size, "mime": mime, "url": url
                                    }));
                                } else if e.method == "Network.requestWillBeSent" {
                                    let url = e.params["request"]["url"].as_str().unwrap_or("-");
                                    let method =
                                        e.params["request"]["method"].as_str().unwrap_or("GET");
                                    rows.push(format!(
                                        "{method:<6}  -       -                         {url}"
                                    ));
                                    entries.push(serde_json::json!({
                                        "method": method, "url": url
                                    }));
                                }
                            }
                        }
                        (rows.join("\n"), serde_json::json!({ "entries": entries }))
                    }
                    other => {
                        return Err(ToolError::Browser(format!(
                            "unknown source mode `{other}` (supported: dom, raw, css, js, network)"
                        )));
                    }
                };
                let total = content.chars().count();
                let slice: String = content
                    .chars()
                    .skip(offset)
                    .take(SOURCE_PAGE_CHARS)
                    .collect();
                let mut reply = serde_json::json!({
                    "what": what,
                    "offset": offset,
                    "total": total,
                    "html": slice
                });
                if let (Some(dst), Some(src)) = (reply.as_object_mut(), extra.as_object()) {
                    for (k, v) in src {
                        dst.insert(k.clone(), v.clone());
                    }
                }
                Ok(reply)
            }
            "cdp" => {
                let method = input
                    .get("method")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ToolError::Browser("cdp requires method".to_owned()))?;
                if !is_allowed_cdp_method(method) {
                    return Err(ToolError::Browser(format!(
                        "cdp method `{method}` is not in the allowlist"
                    )));
                }
                let params = input
                    .get("params")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({}));
                let reply = self.transport.send_dynamic(method, &params)?;
                if method == "Page.captureScreenshot"
                    && let Some(data) = reply["data"].as_str()
                {
                    return Ok(serde_json::json!({
                        "format": "png",
                        "data": data,
                        "text": "Screenshot (device pixels)."
                    }));
                }
                let json =
                    serde_json::to_string_pretty(&reply).unwrap_or_else(|_| "null".to_owned());
                let truncated = if json.chars().count() > CDP_MAX_CHARS {
                    let head: String = json.chars().take(CDP_MAX_CHARS).collect();
                    format!(
                        "{head}\n… ({} more chars)",
                        json.chars().count() - CDP_MAX_CHARS
                    )
                } else {
                    json
                };
                Ok(serde_json::json!({ "result": reply, "text": truncated }))
            }
            "tabs" => Err(ToolError::Browser(
                "action `tabs` must be handled by the browser panel host".to_owned(),
            )),
            other => Err(ToolError::Browser(format!(
                "unsupported browser action `{other}`"
            ))),
        }
    }
}
