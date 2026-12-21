use std::sync::Arc;

use serde_json::Value;

use crate::{BrowserError, EventLog, Result};

pub mod dom;
pub mod emulation;
pub mod input;
pub mod page;
pub mod screenshot;
pub mod target;

/// One Chrome DevTools Protocol command.
#[derive(Clone, Debug, PartialEq)]
pub struct CdpCommand {
    pub method: &'static str,
    pub params: Value,
}

/// Something that can send CDP commands to a page: WebView2 native call, remote-debugging port, mock.
pub trait CdpTransport: Send + Sync {
    fn send(&self, command: &CdpCommand) -> Result<Value>;

    /// Sends a command to an attached target session (an out-of-process iframe, a worker). Needs
    /// `Target.setAutoAttach { flatten: true }` first; the session id comes from `Target.attachedToTarget`.
    fn send_to_session(&self, _session_id: &str, _command: &CdpCommand) -> Result<Value> {
        Err(BrowserError::Unsupported("target sessions"))
    }

    /// Events this transport receives, if it can receive any.
    fn events(&self) -> Option<Arc<EventLog>> {
        None
    }
}
