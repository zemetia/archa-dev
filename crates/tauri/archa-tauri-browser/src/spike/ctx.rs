use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use archa_tools::BrowserControl;
use tauri::{AppHandle, Manager, Runtime, Webview, Window};

use super::fixtures::Fixtures;
use super::util::wait_for;
use super::{Phase, SpikeConfig};
use crate::{BrowserPanel, CdpBrowser, PanelBounds, TauriBrowser, WebviewCdp};

/// Everything a scenario needs: the app, the UI webview driven over CDP, the browser panel, the test server.
pub struct Ctx<R: Runtime> {
    pub app: AppHandle<R>,
    pub window: Window<R>,
    /// The React UI webview, driven over CDP like any page (to read layout and inject overlays).
    pub ui: CdpBrowser<WebviewCdp<R>>,
    pub panel: BrowserPanel<R>,
    pub fx: Fixtures,
    pub out: PathBuf,
    browser: TauriBrowser<R>,
}

impl<R: Runtime> Ctx<R> {
    /// Waits for the UI, opens the Browser route (React reserves the slot and Rust creates the webview there).
    pub fn start(app: &AppHandle<R>, config: &SpikeConfig) -> Result<Self, String> {
        let window = wait_for(Duration::from_secs(30), || app.get_window("main"))
            .ok_or("main window did not appear")?;
        let main = wait_for(Duration::from_secs(30), || app.get_webview("main"))
            .ok_or("main webview did not appear")?;
        let ui = CdpBrowser::new(WebviewCdp::attach(main).map_err(|e| e.to_string())?);
        let ready = wait_for(Duration::from_secs(30), || {
            ui.eval("document.readyState === 'complete' && !!document.querySelector('nav')")
                .ok()
                .filter(|v| v == &serde_json::Value::Bool(true))
        });
        if ready.is_none() {
            return Err(
                "the UI did not load (run through `cargo tauri dev` so Vite serves it)".into(),
            );
        }
        let ctx = Self {
            app: app.clone(),
            window,
            ui,
            panel: BrowserPanel::new(app.clone(), config.profile.clone()),
            fx: Fixtures::start().map_err(|e| e.to_string())?,
            out: config.out_dir.clone(),
            browser: TauriBrowser::new(app.clone()),
        };
        if config.phase == Phase::All {
            ctx.open_browser_route()?;
        } else {
            // The persistence check does not need the React route; it only needs the webview.
            ctx.panel
                .ensure(
                    &PanelBounds {
                        x: 250.0,
                        y: 120.0,
                        width: 800.0,
                        height: 500.0,
                    },
                    "about:blank",
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(ctx)
    }

    /// Navigates the UI to `#browser`; React's `useBrowserSlot` then calls `browser_set_bounds`.
    pub fn open_browser_route(&self) -> Result<Webview<R>, String> {
        self.ui
            .eval("location.hash = '#browser'; true")
            .map_err(|e| e.to_string())?;
        wait_for(Duration::from_secs(15), || self.panel.webview())
            .ok_or_else(|| "React did not create the browser webview within 15 s".into())
    }

    /// The agent-facing browser over the panel webview.
    pub fn browser(&self) -> Result<Arc<CdpBrowser<WebviewCdp<R>>>, String> {
        self.browser.control().map_err(|e| e.to_string())
    }

    pub fn goto(&self, url: &str) -> Result<Arc<CdpBrowser<WebviewCdp<R>>>, String> {
        let b = self.browser()?;
        b.navigate(url).map_err(|e| e.to_string())?;
        Ok(b)
    }
}
