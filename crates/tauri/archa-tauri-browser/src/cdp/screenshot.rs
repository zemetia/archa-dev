use serde_json::json;

use super::CdpCommand;

/// PNG screenshot of the viewport, or of the whole page when `full_page`.
#[must_use]
pub fn capture(full_page: bool) -> CdpCommand {
    CdpCommand {
        method: "Page.captureScreenshot",
        params: json!({ "format": "png", "captureBeyondViewport": full_page }),
    }
}
