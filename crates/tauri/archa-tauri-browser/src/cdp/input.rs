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

/// Presses and releases one key (`key` is a DOM key name such as `Enter`, `Tab`, `a`).
#[must_use]
pub fn key_press(key: &str) -> Vec<CdpCommand> {
    let (code, vk) = match key {
        "Enter" => ("Enter", 13),
        "Tab" => ("Tab", 9),
        "Escape" => ("Escape", 27),
        "Backspace" => ("Backspace", 8),
        _ => ("", 0),
    };
    // A printable key also needs `text` so the page receives `keypress`/`input`.
    let text = if key.chars().count() == 1 {
        key
    } else if key == "Enter" {
        "\r"
    } else {
        ""
    };
    ["keyDown", "keyUp"]
        .into_iter()
        .map(|kind| CdpCommand {
            method: "Input.dispatchKeyEvent",
            params: json!({
                "type": kind,
                "key": key, "code": code, "windowsVirtualKeyCode": vk,
                "text": if kind == "keyDown" { text } else { "" },
            }),
        })
        .collect()
}
