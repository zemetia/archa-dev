use archa_tools::{BrowserControl, Result as ToolResult, ToolError};
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime, Webview};

use crate::BrowserError;
use crate::Result;
use crate::cdp::{CdpCommand, CdpTransport};
use crate::control::CdpBrowser;

/// CDP over a Tauri webview.
///
/// Preferred route on Windows is WebView2's `CallDevToolsProtocolMethod` (no open port); that needs
/// platform code via `Webview::with_webview` and is the subject of the spike. Until then every call
/// reports `Unsupported`, which keeps the rest of the stack testable.
pub struct WebviewCdp<R: Runtime> {
    webview: Webview<R>,
}

impl<R: Runtime> WebviewCdp<R> {
    pub fn new(webview: Webview<R>) -> Self {
        Self { webview }
    }

    #[must_use]
    pub fn label(&self) -> &str {
        self.webview.label()
    }
}

impl<R: Runtime> CdpTransport for WebviewCdp<R> {
    fn send(&self, _command: &CdpCommand) -> Result<Value> {
        Err(BrowserError::Unsupported(
            "WebView2 CallDevToolsProtocolMethod spike pending",
        ))
    }
}

/// The `BrowserControl` the desktop shell injects into `archa-api`. It looks the browser webview up on every call, so
/// it can be injected at startup, before that webview exists; until then calls fail with `BrowserUnavailable`.
pub struct TauriBrowser<R: Runtime> {
    app: AppHandle<R>,
}

impl<R: Runtime> TauriBrowser<R> {
    /// Label of the window that hosts the in-app browser (a window of its own; the stage-1 spike may change this).
    pub const WEBVIEW_LABEL: &'static str = "browser";

    pub fn new(app: AppHandle<R>) -> Self {
        Self { app }
    }

    fn with_view<T>(
        &self,
        f: impl FnOnce(&CdpBrowser<WebviewCdp<R>>) -> ToolResult<T>,
    ) -> ToolResult<T> {
        let view = self
            .app
            .get_webview_window(Self::WEBVIEW_LABEL)
            .map(|window| Webview::clone(window.as_ref()))
            .ok_or(ToolError::BrowserUnavailable)?;
        f(&CdpBrowser::new(WebviewCdp::new(view)))
    }
}

impl<R: Runtime> BrowserControl for TauriBrowser<R> {
    fn navigate(&self, url: &str) -> ToolResult<()> {
        self.with_view(|b| b.navigate(url))
    }

    fn click(&self, selector: &str) -> ToolResult<()> {
        self.with_view(|b| b.click(selector))
    }

    fn type_text(&self, selector: &str, text: &str) -> ToolResult<()> {
        self.with_view(|b| b.type_text(selector, text))
    }

    fn screenshot(&self, full_page: bool) -> ToolResult<Vec<u8>> {
        self.with_view(|b| b.screenshot(full_page))
    }

    fn read_source(&self) -> ToolResult<String> {
        self.with_view(BrowserControl::read_source)
    }
}
