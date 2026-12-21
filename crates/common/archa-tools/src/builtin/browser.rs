//! Browser tools. Registered only when the host supplied a real browser (`ToolRegistry::register_browser_tools`).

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
