use std::{collections::BTreeMap, sync::Arc};

use archa_models::Document;
use serde::Serialize;
use serde_json::{Value, json};

use crate::{BrowserControl, NoBrowser, Result, ToolError, builtin};

/// What a tool works on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolScope {
    /// One document: the caller picks it (`doc` argument, default the active one) and persists it afterwards.
    Document,
    /// The host itself (the in-app browser, the app): no document needed, nothing to persist.
    Global,
}

/// What a tool call works with. Tools mutate the document; the caller persists it.
pub struct ToolContext {
    /// Present for [`ToolScope::Document`] tools, `None` for global ones.
    pub document: Option<Document>,
    /// The in-app browser, or [`NoBrowser`] when the host has none.
    pub browser: Arc<dyn BrowserControl>,
}

impl ToolContext {
    /// Context for a document-scoped call.
    #[must_use]
    pub fn new(document: Document) -> Self {
        Self {
            document: Some(document),
            browser: NoBrowser::shared(),
        }
    }

    /// Context for a global call (no document).
    #[must_use]
    pub fn global() -> Self {
        Self {
            document: None,
            browser: NoBrowser::shared(),
        }
    }

    /// The document of a document-scoped call.
    pub fn document(&self) -> Result<&Document> {
        self.document.as_ref().ok_or(ToolError::NeedsDocument)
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
    /// Document-bound by default; global tools (browser, app) override this.
    fn scope(&self) -> ToolScope {
        ToolScope::Document
    }
    /// JSON Schema of the tool's own arguments. For document-scoped tools the registry adds the required `document`
    /// argument to what clients see in [`ToolRegistry::list`].
    fn input_schema(&self) -> Value;
    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value>;
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ToolInfo {
    pub name: &'static str,
    pub description: &'static str,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
    /// Not part of the MCP tool shape; hosts use it to decide whether a call needs a document.
    #[serde(skip)]
    pub scope: ToolScope,
}

/// What clients see: the tool's schema, plus the optional `doc` argument for document-scoped tools. `doc` is a document
/// id, `.archa` path or name (same as the Electron app's MCP); without it the active document is used.
fn client_schema(tool: &dyn Tool) -> Value {
    let mut schema = tool.input_schema();
    if tool.scope() == ToolScope::Document
        && let Some(object) = schema.as_object_mut()
    {
        let properties = object.entry("properties").or_insert_with(|| json!({}));
        if let Some(properties) = properties.as_object_mut() {
            properties.insert("doc".to_owned(), doc_property());
        }
    }
    schema
}

/// The `doc` argument every document-scoped tool accepts (shared by the API's workspace tools).
#[must_use]
pub fn doc_property() -> Value {
    json!({
        "type": "string",
        "description": "Document to act on: its id, its .archa path, or its name (list_documents shows the known ones). Default: the active document."
    })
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
                input_schema: client_schema(t.as_ref()),
                scope: t.scope(),
            })
            .collect()
    }

    /// Scope of a registered tool, `None` for an unknown name.
    #[must_use]
    pub fn scope_of(&self, name: &str) -> Option<ToolScope> {
        self.tools.get(name).map(|t| t.scope())
    }

    pub fn call(&self, name: &str, input: Value, ctx: &mut ToolContext) -> Result<Value> {
        let tool = self
            .tools
            .get(name)
            .ok_or_else(|| ToolError::Unknown(name.to_owned()))?;
        if tool.scope() == ToolScope::Document && ctx.document.is_none() {
            return Err(ToolError::NeedsDocument);
        }
        tool.call(ctx, input)
    }
}
