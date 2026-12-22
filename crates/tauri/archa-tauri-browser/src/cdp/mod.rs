use std::sync::Arc;

use serde_json::Value;

use crate::{BrowserError, EventLog, Result};

pub mod dom;
pub mod emulation;
pub mod input;
pub mod page;
pub mod screenshot;
pub mod target;

/// One Chrome DevTools Protocol command.
#[derive(Clone, Debug, PartialEq)]
pub struct CdpCommand {
    pub method: &'static str,
    pub params: Value,
}

/// Safe CDP method allowlist for the dynamic `cdp` browser action.
/// Explicit list only (no wildcards): excludes `Page.navigate` (must go through `normalize_navigation_url`),
/// `Page.setDownloadBehavior`, `Page.setBypassCSP`, `Page.addScriptToEvaluateOnNewDocument`, `Page.printToPDF`,
/// `Runtime.evaluate` / `Runtime.callFunctionOn` (use the dedicated `evaluate` action),
/// `Network.getCookies` / `Network.getAllCookies` (cross-origin cookie exfiltration),
/// `Target.setAutoAttach`, `Emulation.setUserAgentOverride`, `Browser.*`, `SystemInfo.*`, `Tracing.*`, and `Fetch.*`.
pub fn is_allowed_cdp_method(method: &str) -> bool {
    matches!(
        method.trim(),
        // Page inspection / capture (no navigation, CSP bypass, download hijack, or script injection)
        "Page.getLayoutMetrics"
            | "Page.captureScreenshot"
            | "Page.getNavigationHistory"
            | "Page.getFrameTree"
            // DOM inspection
            | "DOM.getDocument"
            | "DOM.getOuterHTML"
            | "DOM.querySelector"
            | "DOM.querySelectorAll"
            | "DOM.getAttributes"
            | "DOM.getBoxModel"
            | "DOM.getNodeForLocation"
            | "DOM.focus"
            // CSS inspection
            | "CSS.enable"
            | "CSS.disable"
            | "CSS.getComputedStyleForNode"
            | "CSS.getMatchedStylesForNode"
            | "CSS.getInlineStylesForNode"
            | "CSS.getStyleSheetText"
            // Input dispatch
            | "Input.dispatchMouseEvent"
            | "Input.dispatchKeyEvent"
            | "Input.insertText"
            | "Input.dispatchDragEvent"
            | "Input.dispatchTouchEvent"
            // Viewport emulation
            | "Emulation.setDeviceMetricsOverride"
            | "Emulation.clearDeviceMetricsOverride"
            | "Emulation.setTouchEmulationEnabled"
            | "Emulation.setEmulatedMedia"
            // Network monitoring (read-only response body + enable/disable; no cookie dump or header override)
            | "Network.enable"
            | "Network.disable"
            | "Network.getResponseBody"
            // Console / Log & Accessibility tree
            | "Log.enable"
            | "Log.disable"
            | "Log.clear"
            | "Accessibility.getFullAXTree"
            | "Accessibility.getPartialAXTree"
    )
}

/// Something that can send CDP commands to a page: WebView2 native call, remote-debugging port, mock.
pub trait CdpTransport: Send + Sync {
    fn send(&self, command: &CdpCommand) -> Result<Value>;

    /// Sends a dynamic CDP command whose method name is determined at runtime (validated against
    /// [`is_allowed_cdp_method`] by callers).
    fn send_dynamic(&self, _method: &str, _params: &Value) -> Result<Value> {
        Err(BrowserError::Unsupported("dynamic CDP commands"))
    }

    /// Sends a command to an attached target session (an out-of-process iframe, a worker). Needs
    /// `Target.setAutoAttach { flatten: true }` first; the session id comes from `Target.attachedToTarget`.
    fn send_to_session(&self, _session_id: &str, _command: &CdpCommand) -> Result<Value> {
        Err(BrowserError::Unsupported("target sessions"))
    }

    /// Events this transport receives, if it can receive any.
    fn events(&self) -> Option<Arc<EventLog>> {
        None
    }
}
