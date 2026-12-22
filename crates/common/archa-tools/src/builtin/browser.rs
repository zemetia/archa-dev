//! Browser tools. Registered only when the host supplied a real browser (`ToolRegistry::register_browser_tools`).
//! Exposes both Electron 1.20.0's unified `browser` tool and the granular `browser_*` tools.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use crate::{Result, Tool, ToolContext, ToolError, ToolScope};

fn text_arg<'a>(tool: &'static str, input: &'a Value, key: &str) -> Result<&'a str> {
    input
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::BadInput {
            tool,
            reason: format!("missing string argument `{key}`"),
        })
}

fn schema(properties: &Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

/// Unified `browser` tool matching Electron 1.20.0's exact MCP tool name (`browser`).
/// Delegates to the injected `BrowserControl` (WebView2/CDP in Tauri desktop).
pub struct BrowserTool;

impl Tool for BrowserTool {
    fn name(&self) -> &'static str {
        "browser"
    }

    fn description(&self) -> &'static str {
        "Built-in web browser (CDP): open/navigate a URL, click a CSS selector, type text, read HTML source, or capture a PNG screenshot."
    }

    fn scope(&self) -> ToolScope {
        ToolScope::Global
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["open", "navigate", "click", "type", "screenshot", "source", "read_source"],
                    "description": "Browser action to perform."
                },
                "url": { "type": "string", "description": "URL for open/navigate." },
                "selector": { "type": "string", "description": "CSS selector for click/type." },
                "text": { "type": "string", "description": "Text to type for type." },
                "fullPage": { "type": "boolean", "description": "Full-page screenshot when true." },
                "full_page": { "type": "boolean", "description": "Alias for fullPage." }
            },
            "required": ["action"]
        })
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        let action = text_arg(self.name(), &input, "action")?
            .trim()
            .to_ascii_lowercase();
        match action.as_str() {
            "open" | "navigate" => {
                let url = text_arg(self.name(), &input, "url")?;
                ctx.browser.navigate(url)?;
                Ok(json!({ "ok": true, "url": url }))
            }
            "click" => {
                let selector = text_arg(self.name(), &input, "selector")?;
                ctx.browser.click(selector)?;
                Ok(json!({ "ok": true, "selector": selector }))
            }
            "type" => {
                let selector = text_arg(self.name(), &input, "selector")?;
                let text = text_arg(self.name(), &input, "text")?;
                ctx.browser.type_text(selector, text)?;
                Ok(json!({ "ok": true, "selector": selector }))
            }
            "screenshot" => {
                let full_page = input
                    .get("fullPage")
                    .or_else(|| input.get("full_page"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let png = ctx.browser.screenshot(full_page)?;
                Ok(json!({
                    "format": "png",
                    "bytes": png.len(),
                    "data": STANDARD.encode(png)
                }))
            }
            "source" | "read_source" => {
                let html = ctx.browser.read_source()?;
                Ok(json!({ "html": html }))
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
        "Open a URL in the in-app browser."
    }

    fn scope(&self) -> ToolScope {
        ToolScope::Global
    }

    fn input_schema(&self) -> Value {
        schema(&json!({ "url": { "type": "string" } }), &["url"])
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        ctx.browser
            .navigate(text_arg(self.name(), &input, "url")?)?;
        Ok(json!({ "ok": true }))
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
