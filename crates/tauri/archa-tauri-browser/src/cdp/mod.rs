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
/// Matches Electron's general debugging/inspection surface while blocking destructive
/// browser-level commands (`Browser.*`, `SystemInfo.*`, `Tracing.*`, `Fetch.*`, etc.).
pub fn is_allowed_cdp_method(method: &str) -> bool {
    let m = method.trim();
    if m.is_empty() {
        return false;
    }
    if m.starts_with("Page.") || m.starts_with("DOM.") || m.starts_with("CSS.") {
        return true;
    }
    matches!(
        m,
        "Runtime.evaluate"
            | "Runtime.callFunctionOn"
            | "Runtime.getProperties"
            | "Runtime.releaseObject"
            | "Runtime.enable"
            | "Runtime.disable"
            | "Input.dispatchMouseEvent"
            | "Input.dispatchKeyEvent"
            | "Input.insertText"
            | "Input.dispatchDragEvent"
            | "Input.dispatchTouchEvent"
            | "Emulation.setDeviceMetricsOverride"
            | "Emulation.clearDeviceMetricsOverride"
            | "Emulation.setTouchEmulationEnabled"
            | "Emulation.setEmulatedMedia"
            | "Emulation.setUserAgentOverride"
            | "Network.enable"
            | "Network.disable"
            | "Network.getCookies"
            | "Network.getAllCookies"
            | "Network.getResponseBody"
            | "Network.setExtraHTTPHeaders"
            | "Log.enable"
            | "Log.disable"
            | "Log.clear"
            | "Accessibility.getFullAXTree"
            | "Accessibility.getPartialAXTree"
            | "Target.getTargets"
            | "Target.setAutoAttach"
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
