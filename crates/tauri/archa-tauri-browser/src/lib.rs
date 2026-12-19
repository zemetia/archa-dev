//! The browser the AI agent drives. Everything that touches `tauri` is in `webview.rs`;
//! `cdp/` only builds protocol messages, so it is testable without a window.
//! See docs/blueprint/07-cdp-spike.md for the open question this crate exists to answer.

pub mod cdp;
mod error;
mod profile;
mod webview;

pub use error::{BrowserError, Result};
pub use profile::BrowserProfile;
pub use webview::WebviewCdp;
