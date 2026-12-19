use serde_json::json;

use super::CdpCommand;

/// Evaluates a JS expression and returns its value (awaiting promises).
#[must_use]
pub fn evaluate(expression: &str) -> CdpCommand {
    CdpCommand {
        method: "Runtime.evaluate",
        params: json!({ "expression": expression, "returnByValue": true, "awaitPromise": true }),
    }
}

/// Accessibility tree, the basis for the agent's text snapshot.
#[must_use]
pub fn accessibility_tree() -> CdpCommand {
    CdpCommand {
        method: "Accessibility.getFullAXTree",
        params: json!({}),
    }
}
