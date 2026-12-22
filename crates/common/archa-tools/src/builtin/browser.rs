//! Browser tools. Registered only when the host supplied a real browser (`ToolRegistry::register_browser_tools`).
//! Exposes Electron 1.20.0's unified `browser` tool (25 actions total: 24 Electron `BROWSER_ACTIONS` + `source`,
//! with no non-Electron `navigate`/`read_source` aliases), plus the granular `browser_*` tools.
//! Note: `upload`, `download`, `tabs`, dynamic `cdp`, and `source` modes `css`/`js`/`network` require host dispatch
//! from the browser panel; see `docs/knowledge/browser-stage7.md`.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use crate::url::{normalize_navigation_url, search_url};
use crate::{Result, Tool, ToolContext, ToolError, ToolScope};

/// Exact Electron v1.20.0 `BROWSER_ACTIONS` plus `source`.
pub const BROWSER_ACTIONS: &[&str] = &[
    "open",
    "search",
    "back",
    "forward",
    "reload",
    "snapshot",
    "screenshot",
    "images",
    "element",
    "console",
    "download",
    "click",
    "hover",
    "type",
    "press",
    "scroll",
    "select",
    "drag",
    "upload",
    "wait",
    "evaluate",
    "resize",
    "tabs",
    "cdp",
    "source",
];

fn text_arg<'a>(tool: &'static str, input: &'a Value, key: &str) -> Result<&'a str> {
    input
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::BadInput {
            tool,
            reason: format!("missing string argument `{key}`"),
        })
}

fn validated_url(tool: &'static str, raw: &str) -> Result<String> {
    normalize_navigation_url(raw).map_err(|reason| ToolError::BadInput { tool, reason })
}

fn schema(properties: &Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

/// Unified `browser` tool matching Electron 1.20.0's exact MCP tool name (`browser`) and action surface.
/// Delegates to the injected `BrowserControl` (WebView2/CDP in Tauri desktop).
pub struct BrowserTool;

impl Tool for BrowserTool {
    fn name(&self) -> &'static str {
        "browser"
    }

    fn description(&self) -> &'static str {
        "Built-in web browser (CDP): open, search, back, forward, reload, snapshot, screenshot, images, element, console, download, click, hover, type, press, scroll, select, drag, upload, wait, evaluate, resize, tabs, cdp, source."
    }

    fn scope(&self) -> ToolScope {
        ToolScope::Global
    }

    #[allow(clippy::too_many_lines)]
    fn input_schema(&self) -> Value {
        let mut p = serde_json::Map::new();
        let mut add = |k: &str, v: Value| {
            p.insert(k.to_owned(), v);
        };
        add(
            "action",
            json!({ "type": "string", "enum": BROWSER_ACTIONS, "description": "Browser action to perform." }),
        );
        add(
            "url",
            json!({ "type": "string", "description": "open, tabs(op:new), download: http(s) URL, localhost:port, or bare domain." }),
        );
        add(
            "query",
            json!({ "type": "string", "description": "search: query string." }),
        );
        add(
            "kind",
            json!({ "type": "string", "enum": ["web", "images"], "description": "search: web (default) or images." }),
        );
        add(
            "ref",
            json!({ "type": "string", "description": "Target element ref from snapshot/images." }),
        );
        add(
            "selector",
            json!({ "type": "string", "description": "Target CSS selector." }),
        );
        add(
            "text",
            json!({ "type": "string", "description": "type: text to type. click/hover/scroll/element/wait: visible text." }),
        );
        add(
            "x",
            json!({ "type": "number", "description": "Viewport CSS x coordinate." }),
        );
        add(
            "y",
            json!({ "type": "number", "description": "Viewport CSS y coordinate." }),
        );
        add(
            "button",
            json!({ "type": "string", "enum": ["left", "right", "middle"], "description": "click: mouse button." }),
        );
        add(
            "clickCount",
            json!({ "type": "integer", "minimum": 1, "maximum": 3, "description": "click: 2 = double-click." }),
        );
        add(
            "key",
            json!({ "type": "string", "description": "press: key or combo (e.g. Enter, Tab, Control+a)." }),
        );
        add(
            "clear",
            json!({ "type": "boolean", "description": "type: clear first. console: empty log after read." }),
        );
        add(
            "submit",
            json!({ "type": "boolean", "description": "type: press Enter afterwards." }),
        );
        add(
            "dx",
            json!({ "type": "number", "description": "scroll: horizontal wheel delta px." }),
        );
        add(
            "dy",
            json!({ "type": "number", "description": "scroll: vertical wheel delta px." }),
        );
        add(
            "edge",
            json!({ "type": "string", "enum": ["top", "bottom", "left", "right"], "description": "scroll: jump to edge." }),
        );
        add(
            "value",
            json!({ "type": "string", "description": "select: option value or label." }),
        );
        add(
            "toRef",
            json!({ "type": "string", "description": "drag: drop target ref." }),
        );
        add(
            "toSelector",
            json!({ "type": "string", "description": "drag: drop target selector." }),
        );
        add(
            "toX",
            json!({ "type": "number", "description": "drag: drop viewport x." }),
        );
        add(
            "toY",
            json!({ "type": "number", "description": "drag: drop viewport y." }),
        );
        add(
            "files",
            json!({ "type": "array", "items": { "type": "string" }, "description": "upload: absolute file paths." }),
        );
        add(
            "ms",
            json!({ "type": "integer", "minimum": 0, "maximum": 60000, "description": "wait: sleep duration in ms." }),
        );
        add(
            "timeout",
            json!({ "type": "integer", "minimum": 100, "maximum": 60000, "description": "wait: timeout in ms." }),
        );
        add(
            "gone",
            json!({ "type": "boolean", "description": "wait: wait for target to disappear." }),
        );
        add(
            "expression",
            json!({ "type": "string", "description": "evaluate: JS expression to run in the page." }),
        );
        add(
            "minSize",
            json!({ "type": "integer", "minimum": 0, "maximum": 4000, "description": "images: minimum CSS size." }),
        );
        add(
            "path",
            json!({ "type": "string", "description": "download: destination path." }),
        );
        add(
            "capture",
            json!({ "type": "boolean", "description": "download: capture element screenshot." }),
        );
        add(
            "fullPage",
            json!({ "type": "boolean", "description": "screenshot: whole scrollable page." }),
        );
        add(
            "labels",
            json!({ "type": "boolean", "description": "screenshot: draw element refs." }),
        );
        add(
            "interactiveOnly",
            json!({ "type": "boolean", "description": "snapshot: interactive elements only." }),
        );
        add(
            "viewportOnly",
            json!({ "type": "boolean", "description": "snapshot: viewport elements only." }),
        );
        add(
            "all",
            json!({ "type": "boolean", "description": "console: whole log." }),
        );
        add(
            "width",
            json!({ "type": "integer", "minimum": 200, "maximum": 4000, "description": "resize: viewport width." }),
        );
        add(
            "height",
            json!({ "type": "integer", "minimum": 200, "maximum": 4000, "description": "resize: viewport height." }),
        );
        add(
            "mobile",
            json!({ "type": "boolean", "description": "resize: emulate touch mobile." }),
        );
        add(
            "reset",
            json!({ "type": "boolean", "description": "resize: reset emulated viewport." }),
        );
        add(
            "op",
            json!({ "type": "string", "enum": ["list", "new", "switch", "close"], "description": "tabs: operation." }),
        );
        add(
            "tabId",
            json!({ "type": "string", "description": "tabs: target tab id." }),
        );
        add(
            "method",
            json!({ "type": "string", "description": "cdp: Chrome DevTools Protocol method." }),
        );
        add(
            "params",
            json!({ "type": "object", "description": "cdp: Chrome DevTools Protocol params." }),
        );
        add(
            "what",
            json!({ "type": "string", "enum": ["dom", "raw", "css", "js", "network"], "description": "source: dom (default), raw, css, js, or network." }),
        );
        add(
            "offset",
            json!({ "type": "integer", "minimum": 0, "description": "source: character offset for pagination." }),
        );
        json!({
            "type": "object",
            "properties": Value::Object(p),
            "required": ["action"]
        })
    }

    #[allow(clippy::too_many_lines)]
    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        let action = text_arg(self.name(), &input, "action")?
            .trim()
            .to_ascii_lowercase();
        if !BROWSER_ACTIONS.contains(&action.as_str()) {
            return Err(ToolError::BadInput {
                tool: self.name(),
                reason: format!("unknown browser action `{action}`"),
            });
        }

        match action.as_str() {
            "open" => {
                let raw = text_arg(self.name(), &input, "url")?;
                let url = validated_url(self.name(), raw)?;
                ctx.browser.navigate(&url)?;
                Ok(json!({ "ok": true, "url": url }))
            }
            "search" => {
                let query = text_arg(self.name(), &input, "query")?;
                let images = input.get("kind").and_then(Value::as_str) == Some("images");
                let url = search_url(query, images);
                ctx.browser.navigate(&url)?;
                Ok(json!({ "ok": true, "url": url, "query": query }))
            }
            "back" => {
                ctx.browser.back()?;
                Ok(json!({ "ok": true }))
            }
            "forward" => {
                ctx.browser.forward()?;
                Ok(json!({ "ok": true }))
            }
            "reload" => {
                ctx.browser.reload()?;
                Ok(json!({ "ok": true }))
            }
            "click" => {
                if let Some(selector) = input.get("selector").and_then(Value::as_str) {
                    ctx.browser.click(selector)?;
                    Ok(json!({ "ok": true, "selector": selector }))
                } else if let (Some(x), Some(y)) = (
                    input.get("x").and_then(Value::as_f64),
                    input.get("y").and_then(Value::as_f64),
                ) {
                    ctx.browser.click_at(x, y)?;
                    Ok(json!({ "ok": true, "x": x, "y": y }))
                } else {
                    ctx.browser.run_action("click", &input)
                }
            }
            "type" => {
                let text = text_arg(self.name(), &input, "text")?;
                if let Some(selector) = input.get("selector").and_then(Value::as_str) {
                    ctx.browser.type_text(selector, text)?;
                    if input.get("submit").and_then(Value::as_bool) == Some(true) {
                        ctx.browser.press_key("Enter")?;
                    }
                    Ok(json!({ "ok": true, "selector": selector }))
                } else {
                    ctx.browser.run_action("type", &input)
                }
            }
            "press" => {
                let key = text_arg(self.name(), &input, "key")?;
                ctx.browser.press_key(key)?;
                Ok(json!({ "ok": true, "key": key }))
            }
            "screenshot" => {
                let full_page = input
                    .get("fullPage")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let png = ctx.browser.screenshot(full_page)?;
                Ok(json!({
                    "format": "png",
                    "bytes": png.len(),
                    "data": STANDARD.encode(png)
                }))
            }
            "source" => {
                let what = input.get("what").and_then(Value::as_str).unwrap_or("dom");
                if !matches!(what, "dom" | "raw") {
                    return Err(ToolError::BadInput {
                        tool: self.name(),
                        reason: format!(
                            "source what=`{what}` requires browser panel host dispatch (supported: dom, raw)"
                        ),
                    });
                }
                let html = ctx.browser.read_source()?;
                let offset = input
                    .get("offset")
                    .and_then(Value::as_u64)
                    .and_then(|n| usize::try_from(n).ok())
                    .unwrap_or(0);
                let slice: String = html.chars().skip(offset).take(50_000).collect();
                Ok(json!({
                    "what": what,
                    "offset": offset,
                    "total": html.chars().count(),
                    "html": slice
                }))
            }
            "tabs" => {
                let op = input.get("op").and_then(Value::as_str).unwrap_or("list");
                if op == "new"
                    && let Some(raw) = input.get("url").and_then(Value::as_str)
                    && !raw.trim().is_empty()
                {
                    let mut sanitized = input.clone();
                    sanitized["url"] = Value::String(validated_url(self.name(), raw)?);
                    return ctx.browser.run_action("tabs", &sanitized);
                }
                ctx.browser.run_action("tabs", &input)
            }
            "snapshot" | "images" | "element" | "console" | "download" | "hover" | "scroll"
            | "select" | "drag" | "upload" | "wait" | "evaluate" | "resize" | "cdp" => {
                ctx.browser.run_action(&action, &input)
            }
            other => Err(ToolError::BadInput {
                tool: self.name(),
                reason: format!("unknown browser action `{other}`"),
            }),
        }
    }
}

pub struct BrowserNavigate;

impl Tool for BrowserNavigate {
    fn name(&self) -> &'static str {
        "browser_navigate"
    }

    fn description(&self) -> &'static str {
        "Open an http(s) URL in the in-app browser."
    }

    fn scope(&self) -> ToolScope {
        ToolScope::Global
    }

    fn input_schema(&self) -> Value {
        schema(&json!({ "url": { "type": "string" } }), &["url"])
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        let url = validated_url(self.name(), text_arg(self.name(), &input, "url")?)?;
        ctx.browser.navigate(&url)?;
        Ok(json!({ "ok": true, "url": url }))
    }
}

pub struct BrowserClick;

impl Tool for BrowserClick {
    fn name(&self) -> &'static str {
        "browser_click"
    }

    fn description(&self) -> &'static str {
        "Click the first element matching a CSS selector."
    }

    fn scope(&self) -> ToolScope {
        ToolScope::Global
    }

    fn input_schema(&self) -> Value {
        schema(&json!({ "selector": { "type": "string" } }), &["selector"])
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        ctx.browser
            .click(text_arg(self.name(), &input, "selector")?)?;
        Ok(json!({ "ok": true }))
    }
}

pub struct BrowserType;

impl Tool for BrowserType {
    fn name(&self) -> &'static str {
        "browser_type"
    }

    fn description(&self) -> &'static str {
        "Focus the first element matching a CSS selector and type text into it."
    }

    fn scope(&self) -> ToolScope {
        ToolScope::Global
    }

    fn input_schema(&self) -> Value {
        schema(
            &json!({ "selector": { "type": "string" }, "text": { "type": "string" } }),
            &["selector", "text"],
        )
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        let selector = text_arg(self.name(), &input, "selector")?;
        let text = text_arg(self.name(), &input, "text")?;
        ctx.browser.type_text(selector, text)?;
        Ok(json!({ "ok": true }))
    }
}

pub struct BrowserScreenshot;

impl Tool for BrowserScreenshot {
    fn name(&self) -> &'static str {
        "browser_screenshot"
    }

    fn description(&self) -> &'static str {
        "PNG screenshot of the in-app browser (base64), viewport or full page."
    }

    fn scope(&self) -> ToolScope {
        ToolScope::Global
    }

    fn input_schema(&self) -> Value {
        schema(&json!({ "full_page": { "type": "boolean" } }), &[])
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        let full_page = input
            .get("full_page")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let png = ctx.browser.screenshot(full_page)?;
        Ok(json!({ "format": "png", "bytes": png.len(), "data": STANDARD.encode(png) }))
    }
}

pub struct BrowserReadSource;

impl Tool for BrowserReadSource {
    fn name(&self) -> &'static str {
        "browser_read_source"
    }

    fn description(&self) -> &'static str {
        "HTML source of the page currently open in the in-app browser."
    }

    fn scope(&self) -> ToolScope {
        ToolScope::Global
    }

    fn input_schema(&self) -> Value {
        schema(&json!({}), &[])
    }

    fn call(&self, ctx: &mut ToolContext, _input: Value) -> Result<Value> {
        Ok(json!({ "html": ctx.browser.read_source()? }))
    }
}
