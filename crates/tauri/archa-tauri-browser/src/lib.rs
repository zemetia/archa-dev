//! The browser the AI agent drives. Everything that touches `tauri` is in `webview.rs`;
//! `cdp/` only builds protocol messages and `control.rs` turns them into the `BrowserControl` actions
//! (navigate, click, type, screenshot, read source), so both are testable without a window.
//! See docs/blueprint/07-cdp-spike.md for the open question this crate exists to answer.

pub mod cdp;
mod control;
mod error;
mod profile;
mod webview;

pub use control::CdpBrowser;
pub use error::{BrowserError, Result};
pub use profile::BrowserProfile;
pub use webview::{TauriBrowser, WebviewCdp};
