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

#[must_use]
pub fn get_document() -> CdpCommand {
    CdpCommand {
        method: "DOM.getDocument",
        params: json!({ "depth": 0 }),
    }
}

/// HTML of a node as the browser serialises it right now (after scripts ran).
#[must_use]
pub fn outer_html(node_id: i64) -> CdpCommand {
    CdpCommand {
        method: "DOM.getOuterHTML",
        params: json!({ "nodeId": node_id }),
    }
}
