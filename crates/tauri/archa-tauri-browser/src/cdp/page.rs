use serde_json::json;

use super::CdpCommand;

#[must_use]
pub fn navigate(url: &str) -> CdpCommand {
    CdpCommand {
        method: "Page.navigate",
        params: json!({ "url": url }),
    }
}

#[must_use]
pub fn enable() -> CdpCommand {
    CdpCommand {
        method: "Page.enable",
        params: json!({}),
    }
}

/// Fires once the page's `load` event has run.
pub const LOAD_EVENT: &str = "Page.loadEventFired";
