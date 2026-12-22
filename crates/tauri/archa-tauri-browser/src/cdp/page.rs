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

#[must_use]
pub fn reload() -> CdpCommand {
    CdpCommand {
        method: "Page.reload",
        params: json!({}),
    }
}

#[must_use]
pub fn get_navigation_history() -> CdpCommand {
    CdpCommand {
        method: "Page.getNavigationHistory",
        params: json!({}),
    }
}

#[must_use]
pub fn navigate_to_history_entry(entry_id: i64) -> CdpCommand {
    CdpCommand {
        method: "Page.navigateToHistoryEntry",
        params: json!({ "entryId": entry_id }),
    }
}

/// Fires once the page's `load` event has run.
pub const LOAD_EVENT: &str = "Page.loadEventFired";
