use serde_json::json;

use super::CdpCommand;

/// Left click at viewport CSS pixels: press then release.
#[must_use]
pub fn mouse_click(x: f64, y: f64) -> Vec<CdpCommand> {
    ["mousePressed", "mouseReleased"]
        .into_iter()
        .map(|kind| CdpCommand {
            method: "Input.dispatchMouseEvent",
            params: json!({ "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1 }),
        })
        .collect()
}

#[must_use]
pub fn insert_text(text: &str) -> CdpCommand {
    CdpCommand {
        method: "Input.insertText",
        params: json!({ "text": text }),
    }
}
