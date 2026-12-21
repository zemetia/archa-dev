use serde_json::json;

use super::CdpCommand;

/// Pretends the page runs at `scale` device pixels per CSS pixel (screenshots, `devicePixelRatio`).
#[must_use]
pub fn device_metrics(width: u32, height: u32, scale: f64) -> CdpCommand {
    CdpCommand {
        method: "Emulation.setDeviceMetricsOverride",
        params: json!({ "width": width, "height": height, "deviceScaleFactor": scale, "mobile": false }),
    }
}

#[must_use]
pub fn clear_device_metrics() -> CdpCommand {
    CdpCommand {
        method: "Emulation.clearDeviceMetricsOverride",
        params: json!({}),
    }
}

/// Makes the page believe it is focused and visible even when its window is not (helps hidden panes).
#[must_use]
pub fn focus_emulation(enabled: bool) -> CdpCommand {
    CdpCommand {
        method: "Emulation.setFocusEmulationEnabled",
        params: json!({ "enabled": enabled }),
    }
}
