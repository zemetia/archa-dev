use std::sync::Arc;

use crate::{Result, ToolError};

/// What the AI agent can do in the in-app browser. Defined here so tools (and `archa-ai`) never depend on Tauri:
/// `archa-tauri-browser` implements it and the desktop shell injects it into `archa-api`.
pub trait BrowserControl: Send + Sync {
    fn navigate(&self, url: &str) -> Result<()>;
    fn click(&self, selector: &str) -> Result<()>;
    fn type_text(&self, selector: &str, text: &str) -> Result<()>;
    /// PNG bytes of the viewport, or of the whole page when `full_page`.
    fn screenshot(&self, full_page: bool) -> Result<Vec<u8>>;
    /// HTML source of the current page.
    fn read_source(&self) -> Result<String>;
    /// Left-click at viewport CSS pixels via CDP input dispatch.
    fn click_at(&self, _x: f64, _y: f64) -> Result<()> {
        Err(ToolError::BrowserUnavailable)
    }
    /// Press and release one keyboard key (`Enter`, `Tab`, `a`, ...) via CDP input dispatch.
    fn press_key(&self, _key: &str) -> Result<()> {
        Err(ToolError::BrowserUnavailable)
    }
    /// Navigate back in the active tab's history.
    fn back(&self) -> Result<()> {
        Err(ToolError::BrowserUnavailable)
    }
    /// Navigate forward in the active tab's history.
    fn forward(&self) -> Result<()> {
        Err(ToolError::BrowserUnavailable)
    }
    /// Reload the active tab.
    fn reload(&self) -> Result<()> {
        Err(ToolError::BrowserUnavailable)
    }
    /// Runs any Electron-compatible `browser` action (`open`, `search`, `back`, `forward`, `reload`,
    /// `snapshot`, `screenshot`, `images`, `element`, `console`, `download`, `click`, `hover`, `type`,
    /// `press`, `scroll`, `select`, `drag`, `upload`, `wait`, `evaluate`, `resize`, `tabs`, `cdp`, `source`).
    fn run_action(&self, _action: &str, _input: &serde_json::Value) -> Result<serde_json::Value> {
        Err(ToolError::BrowserUnavailable)
    }
}

/// The "not available" implementation used by the CLI and the MCP server (a headless one may come later).
#[derive(Clone, Copy, Debug, Default)]
pub struct NoBrowser;

impl NoBrowser {
    #[must_use]
    pub fn shared() -> Arc<dyn BrowserControl> {
        Arc::new(Self)
    }
}

impl BrowserControl for NoBrowser {
    fn navigate(&self, _url: &str) -> Result<()> {
        Err(ToolError::BrowserUnavailable)
    }

    fn click(&self, _selector: &str) -> Result<()> {
        Err(ToolError::BrowserUnavailable)
    }

    fn type_text(&self, _selector: &str, _text: &str) -> Result<()> {
        Err(ToolError::BrowserUnavailable)
    }

    fn screenshot(&self, _full_page: bool) -> Result<Vec<u8>> {
        Err(ToolError::BrowserUnavailable)
    }

    fn read_source(&self) -> Result<String> {
        Err(ToolError::BrowserUnavailable)
    }
}
