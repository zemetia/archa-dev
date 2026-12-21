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

/// PNG of the rectangle `width` x `height` CSS pixels from the document origin, beyond the viewport (a full-page shot).
#[must_use]
pub fn capture_clip(width: f64, height: f64) -> CdpCommand {
    CdpCommand {
        method: "Page.captureScreenshot",
        params: json!({
            "format": "png",
            "captureBeyondViewport": true,
            "clip": { "x": 0, "y": 0, "width": width, "height": height, "scale": 1 },
        }),
    }
}

#[must_use]
pub fn layout_metrics() -> CdpCommand {
    CdpCommand {
        method: "Page.getLayoutMetrics",
        params: json!({}),
    }
}

/// Asks the renderer for the image instead of the compositor surface (`fromSurface: false`). Used to try screenshots
/// of a view that is not being composited.
#[must_use]
pub fn capture_from_renderer() -> CdpCommand {
    CdpCommand {
        method: "Page.captureScreenshot",
        params: json!({ "format": "png", "fromSurface": false }),
    }
}
