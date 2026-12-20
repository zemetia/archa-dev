use archa_tools::{BrowserControl, Result as ToolResult, ToolError};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;

use crate::BrowserError;
use crate::cdp::{CdpTransport, dom, input, page, screenshot};

/// The agent-facing browser over any CDP transport (WebView2 native call, debugging port, a test double).
pub struct CdpBrowser<T> {
    transport: T,
}

impl<T: CdpTransport> CdpBrowser<T> {
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    /// Evaluates `expression` in the page and returns its value.
    fn eval(&self, expression: &str) -> ToolResult<Value> {
        let reply = self.transport.send(&dom::evaluate(expression))?;
        if let Some(exception) = reply.get("exceptionDetails") {
            return Err(BrowserError::Cdp(exception.to_string()).into());
        }
        Ok(reply["result"]["value"].clone())
    }
}

fn quoted(selector: &str) -> String {
    serde_json::to_string(selector).unwrap_or_default()
}

impl<T: CdpTransport> BrowserControl for CdpBrowser<T> {
    fn navigate(&self, url: &str) -> ToolResult<()> {
        self.transport.send(&page::navigate(url))?;
        Ok(())
    }

    fn click(&self, selector: &str) -> ToolResult<()> {
        let sel = quoted(selector);
        let at = self.eval(&format!(
            "(() => {{ const e = document.querySelector({sel}); if (!e) return null; \
             e.scrollIntoView({{ block: 'center' }}); const r = e.getBoundingClientRect(); \
             return {{ x: r.x + r.width / 2, y: r.y + r.height / 2 }}; }})()"
        ))?;
        let (Some(x), Some(y)) = (at["x"].as_f64(), at["y"].as_f64()) else {
            return Err(ToolError::Browser(format!("no element matches {selector}")));
        };
        for command in input::mouse_click(x, y) {
            self.transport.send(&command)?;
        }
        Ok(())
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
        let reply = self.transport.send(&screenshot::capture(full_page))?;
        let data = reply["data"]
            .as_str()
            .ok_or_else(|| ToolError::Browser("screenshot reply had no data".to_owned()))?;
        STANDARD
            .decode(data)
            .map_err(|e| ToolError::Browser(e.to_string()))
    }

    fn read_source(&self) -> ToolResult<String> {
        let html = self.eval("document.documentElement.outerHTML")?;
        Ok(html.as_str().unwrap_or_default().to_owned())
    }
}
