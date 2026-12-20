use serde_json::json;

use super::CdpCommand;

#[must_use]
pub fn navigate(url: &str) -> CdpCommand {
    CdpCommand {
        method: "Page.navigate",
        params: json!({ "url": url }),
    }
}
