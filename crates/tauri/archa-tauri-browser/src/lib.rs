//! The browser the AI agent drives. Everything that touches `tauri` is in `webview.rs`;
//! `cdp/` only builds protocol messages and `control.rs` turns them into the `BrowserControl` actions
//! (navigate, click, type, screenshot, read source), so both are testable without a window.
//! See docs/blueprint/07-cdp-spike.md for the open question this crate exists to answer.

pub mod cdp;
mod control;
pub mod download;
mod error;
mod events;
#[cfg(windows)]
mod native;
mod panel;
mod profile;
#[cfg(feature = "cdp-spike")]
pub mod spike;
pub mod url;
mod webview;

pub use control::CdpBrowser;
pub use error::{BrowserError, Result};
pub use events::{CdpEvent, EventLog};
#[cfg(windows)]
pub use native::disable_browser_zoom;
#[cfg(not(windows))]
pub fn disable_browser_zoom<R: tauri::Runtime>(_webview: &tauri::Webview<R>) -> Result<()> {
    Ok(())
}
pub use panel::{
    BrowserAgentBanner, BrowserEmulatedViewport, BrowserPanel, BrowserPanelState, BrowserTabState,
    NativeTabEvent, PanelBounds,
};
pub use profile::BrowserProfile;
pub use webview::{BrowserPanelHost, TauriBrowser, WATCHED_EVENTS, WebviewCdp};
