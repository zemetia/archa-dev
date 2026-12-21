use serde_json::json;

use super::CdpCommand;

/// Attaches to every target (also cross-process iframes) and reports it with `Target.attachedToTarget`.
/// `flatten` makes the session id usable with `CdpTransport::send_to_session`.
#[must_use]
pub fn auto_attach() -> CdpCommand {
    CdpCommand {
        method: "Target.setAutoAttach",
        params: json!({ "autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true }),
    }
}

#[must_use]
pub fn get_targets() -> CdpCommand {
    CdpCommand {
        method: "Target.getTargets",
        params: json!({}),
    }
}
