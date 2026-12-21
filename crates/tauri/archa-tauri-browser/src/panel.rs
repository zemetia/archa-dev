use serde::Deserialize;
use tauri::webview::WebviewBuilder;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Runtime, Webview, WebviewUrl};

use crate::{BrowserError, BrowserProfile, Result, TauriBrowser};

/// Where the browser sits inside the main window, in logical (CSS) pixels measured from the window's client area,
/// which is exactly what `getBoundingClientRect()` returns for the React panel that reserves the space.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct PanelBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The in-app browser as a second webview inside the main window, with its own persistent profile.
pub struct BrowserPanel<R: Runtime> {
    app: AppHandle<R>,
    profile: BrowserProfile,
}

fn panel_error(e: impl std::fmt::Display) -> BrowserError {
    BrowserError::Panel(e.to_string())
}

/// Where a hidden view waits: outside any monitor.
const PARKED: f64 = -20_000.0;

impl<R: Runtime> BrowserPanel<R> {
    /// Label of the window that hosts the panel.
    pub const HOST_WINDOW: &'static str = "main";

    pub fn new(app: AppHandle<R>, profile: BrowserProfile) -> Self {
        Self { app, profile }
    }

    #[must_use]
    pub fn profile(&self) -> &BrowserProfile {
        &self.profile
    }

    /// The browser webview if it was created already.
    #[must_use]
    pub fn webview(&self) -> Option<Webview<R>> {
        self.app.get_webview(TauriBrowser::<R>::WEBVIEW_LABEL)
    }

    /// Creates the webview at `bounds` showing `url` (or returns the existing one).
    /// Its data directory is the profile's, so cookies and logins live apart from the UI webview and survive restarts.
    pub fn ensure(&self, bounds: &PanelBounds, url: &str) -> Result<Webview<R>> {
        if let Some(existing) = self.webview() {
            return Ok(existing);
        }
        let window = self
            .app
            .get_window(Self::HOST_WINDOW)
            .ok_or_else(|| panel_error("main window not found"))?;
        std::fs::create_dir_all(&self.profile.data_dir).map_err(panel_error)?;
        let url = url.parse().map_err(panel_error)?;
        let builder =
            WebviewBuilder::new(TauriBrowser::<R>::WEBVIEW_LABEL, WebviewUrl::External(url))
                .data_directory(self.profile.data_dir.clone());
        window
            .add_child(
                builder,
                LogicalPosition::new(bounds.x, bounds.y),
                LogicalSize::new(bounds.width, bounds.height),
            )
            .map_err(panel_error)
    }

    /// Moves and resizes the webview (creating it on first use) and shows it.
    pub fn set_bounds(&self, bounds: &PanelBounds, url: &str) -> Result<()> {
        let webview = self.ensure(bounds, url)?;
        webview
            .set_position(LogicalPosition::new(bounds.x, bounds.y))
            .map_err(panel_error)?;
        webview
            .set_size(LogicalSize::new(bounds.width, bounds.height))
            .map_err(panel_error)?;
        webview.show().map_err(panel_error)
    }

    /// Takes the view away from the person without stopping it: it is parked far outside the window, still
    /// "visible" to WebView2, so it keeps rendering and the agent can still take screenshots and click (a view hidden
    /// with `Webview::hide` stops answering `Page.captureScreenshot`, see docs/blueprint/cdp-spike.md, risk 5).
    /// No-op before the webview exists.
    pub fn hide(&self) -> Result<()> {
        self.webview().map_or(Ok(()), |w| {
            w.set_position(LogicalPosition::new(PARKED, PARKED))
                .map_err(panel_error)
        })
    }
}
