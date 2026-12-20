use std::{collections::BTreeMap, sync::Arc};

use archa_models::Document;
use serde::Serialize;
use serde_json::Value;

use crate::{BrowserControl, NoBrowser, Result, ToolError, builtin};

/// The document a tool call works on. Tools mutate it; the caller persists it.
pub struct ToolContext {
    pub document: Document,
    /// The in-app browser, or [`NoBrowser`] when the host has none.
    pub browser: Arc<dyn BrowserControl>,
}

impl ToolContext {
    #[must_use]
    pub fn new(document: Document) -> Self {
        Self {
            document,
            browser: NoBrowser::shared(),
        }
    }

    #[must_use]
    pub fn with_browser(mut self, browser: Arc<dyn BrowserControl>) -> Self {
        self.browser = browser;
        self
    }
}

pub trait Tool: Send + Sync {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    /// JSON Schema of the input object.
    fn input_schema(&self) -> Value;
    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value>;
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ToolInfo {
    pub name: &'static str,
    pub description: &'static str,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

#[derive(Default)]
pub struct ToolRegistry {
    tools: BTreeMap<&'static str, Box<dyn Tool>>,
}

impl ToolRegistry {
    #[must_use]
    pub fn with_builtins() -> Self {
        let mut r = Self::default();
        r.register(Box::new(builtin::frames::ListFrames));
        r
    }

    /// Adds the `browser_*` tools. Call only when the host injected a real [`BrowserControl`].
    pub fn register_browser_tools(&mut self) {
        self.register(Box::new(builtin::browser::BrowserNavigate));
        self.register(Box::new(builtin::browser::BrowserClick));
        self.register(Box::new(builtin::browser::BrowserType));
        self.register(Box::new(builtin::browser::BrowserScreenshot));
        self.register(Box::new(builtin::browser::BrowserReadSource));
    }

    pub fn register(&mut self, tool: Box<dyn Tool>) {
        self.tools.insert(tool.name(), tool);
    }

    #[must_use]
    pub fn list(&self) -> Vec<ToolInfo> {
        self.tools
            .values()
            .map(|t| ToolInfo {
                name: t.name(),
                description: t.description(),
                input_schema: t.input_schema(),
            })
            .collect()
    }

    pub fn call(&self, name: &str, input: Value, ctx: &mut ToolContext) -> Result<Value> {
        let tool = self
            .tools
            .get(name)
            .ok_or_else(|| ToolError::Unknown(name.to_owned()))?;
        tool.call(ctx, input)
    }
}
