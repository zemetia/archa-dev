use serde_json::Value;
use tauri::{Runtime, Webview};

use crate::cdp::{CdpCommand, CdpTransport};
use crate::{BrowserError, Result};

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
