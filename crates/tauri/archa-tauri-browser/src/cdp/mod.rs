use serde_json::Value;

use crate::Result;

pub mod dom;
pub mod input;
pub mod page;
pub mod screenshot;

/// One Chrome DevTools Protocol command.
#[derive(Clone, Debug, PartialEq)]
pub struct CdpCommand {
    pub method: &'static str,
    pub params: Value,
}

/// Something that can send CDP commands to a page: WebView2 native call, remote-debugging port, mock.
pub trait CdpTransport: Send + Sync {
    fn send(&self, command: &CdpCommand) -> Result<Value>;
}
