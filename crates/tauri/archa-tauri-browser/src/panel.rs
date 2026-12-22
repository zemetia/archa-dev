use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::webview::WebviewBuilder;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Runtime, Webview, WebviewUrl};

use crate::url::{address_to_url, normalize_url};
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

/// Snapshot of one browser tab matching Electron v1.20.0's `BrowserTab` shape.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserTabState {
    pub id: String,
    pub title: String,
    pub url: String,
    pub loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
}

/// Snapshot of the in-app browser matching Electron v1.20.0's `BrowserState` shape.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserPanelState {
    pub tabs: Vec<BrowserTabState>,
    pub active_id: Option<String>,
    pub agent: Option<BrowserAgentBanner>,
    pub emulated: Option<BrowserEmulatedViewport>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserAgentBanner {
    pub name: String,
    pub action: String,
    pub ts: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserEmulatedViewport {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug)]
struct TabRecord {
    id: String,
    label: String,
    url: String,
    title: String,
}

#[derive(Default)]
struct PanelInner {
    tabs: Vec<TabRecord>,
    active_id: Option<String>,
    bounds: Option<PanelBounds>,
    seq: u64,
}

/// The in-app browser as one or more child webviews inside the main window, all sharing the same persistent
/// profile (`data_directory`) so cookies and logins survive across tabs, windows, and restarts.
pub struct BrowserPanel<R: Runtime> {
    app: AppHandle<R>,
    profile: BrowserProfile,
    inner: Mutex<PanelInner>,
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
        Self {
            app,
            profile,
            inner: Mutex::new(PanelInner::default()),
        }
    }

    #[must_use]
    pub fn profile(&self) -> &BrowserProfile {
        &self.profile
    }

    /// Label of the active tab's webview (defaults to `TauriBrowser::WEBVIEW_LABEL` before any tab exists).
    #[must_use]
    pub fn active_label(&self) -> String {
        let guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        guard
            .active_id
            .as_deref()
            .and_then(|id| guard.tabs.iter().find(|t| t.id == id))
            .map_or_else(
                || TauriBrowser::<R>::WEBVIEW_LABEL.to_owned(),
                |t| t.label.clone(),
            )
    }

    /// The active browser webview if it was created already.
    #[must_use]
    pub fn webview(&self) -> Option<Webview<R>> {
        let label = self.active_label();
        self.app
            .get_webview(&label)
            .or_else(|| self.app.get_webview(TauriBrowser::<R>::WEBVIEW_LABEL))
    }

    /// Builds the current `BrowserPanelState` for the UI (`browser:state` event and `browser_get_state`).
    #[must_use]
    pub fn state(&self) -> BrowserPanelState {
        let guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let tabs = guard
            .tabs
            .iter()
            .map(|t| {
                let url = self
                    .app
                    .get_webview(&t.label)
                    .and_then(|w| w.url().ok())
                    .map_or_else(|| t.url.clone(), |u| u.to_string());
                let title = if t.title.is_empty() {
                    if url == "about:blank" || url.is_empty() {
                        "New tab".to_owned()
                    } else {
                        url.clone()
                    }
                } else {
                    t.title.clone()
                };
                BrowserTabState {
                    id: t.id.clone(),
                    title,
                    url,
                    loading: false,
                    can_go_back: true,
                    can_go_forward: true,
                }
            })
            .collect();
        BrowserPanelState {
            tabs,
            active_id: guard.active_id.clone(),
            agent: None,
            emulated: None,
        }
    }

    fn create_tab_inner(
        &self,
        inner: &mut PanelInner,
        bounds: &PanelBounds,
        url: &str,
    ) -> Result<Webview<R>> {
        let window = self
            .app
            .get_window(Self::HOST_WINDOW)
            .ok_or_else(|| panel_error("main window not found"))?;
        std::fs::create_dir_all(&self.profile.data_dir).map_err(panel_error)?;
        let normalized = if url.trim().is_empty() {
            "about:blank".to_owned()
        } else {
            normalize_url(url).map_err(panel_error)?
        };
        let parsed = normalized.parse().map_err(panel_error)?;
        inner.seq += 1;
        let id = format!("t{}", inner.seq);
        let label = if inner.seq == 1
            && self
                .app
                .get_webview(TauriBrowser::<R>::WEBVIEW_LABEL)
                .is_none()
        {
            TauriBrowser::<R>::WEBVIEW_LABEL.to_owned()
        } else {
            format!("{}-{id}", TauriBrowser::<R>::WEBVIEW_LABEL)
        };
        let builder = WebviewBuilder::new(label.clone(), WebviewUrl::External(parsed))
            .data_directory(self.profile.data_dir.clone());
        let webview = window
            .add_child(
                builder,
                LogicalPosition::new(bounds.x, bounds.y),
                LogicalSize::new(bounds.width, bounds.height),
            )
            .map_err(panel_error)?;
        inner.tabs.push(TabRecord {
            id: id.clone(),
            label,
            url: normalized,
            title: String::new(),
        });
        inner.active_id = Some(id);
        Ok(webview)
    }

    fn apply_layout(&self, inner: &PanelInner) -> Result<()> {
        for tab in &inner.tabs {
            let Some(wv) = self.app.get_webview(&tab.label) else {
                continue;
            };
            let is_active = inner.active_id.as_deref() == Some(tab.id.as_str());
            if is_active && let Some(b) = inner.bounds {
                wv.set_position(LogicalPosition::new(b.x, b.y))
                    .map_err(panel_error)?;
                wv.set_size(LogicalSize::new(b.width, b.height))
                    .map_err(panel_error)?;
                wv.show().map_err(panel_error)?;
            } else {
                wv.set_position(LogicalPosition::new(PARKED, PARKED))
                    .map_err(panel_error)?;
            }
        }
        Ok(())
    }

    /// Creates the first webview at `bounds` showing `url` (or returns the active one).
    /// Its data directory is the profile's, so cookies and logins live apart from the UI webview and survive restarts.
    pub fn ensure(&self, bounds: &PanelBounds, url: &str) -> Result<Webview<R>> {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.bounds = Some(*bounds);
        if let Some(active_id) = inner.active_id.clone()
            && let Some(tab) = inner.tabs.iter().find(|t| t.id == active_id)
            && let Some(existing) = self.app.get_webview(&tab.label)
        {
            return Ok(existing);
        }
        if let Some(existing) = self.app.get_webview(TauriBrowser::<R>::WEBVIEW_LABEL) {
            if inner.tabs.is_empty() {
                inner.seq = inner.seq.max(1);
                inner.tabs.push(TabRecord {
                    id: "t1".to_owned(),
                    label: TauriBrowser::<R>::WEBVIEW_LABEL.to_owned(),
                    url: existing
                        .url()
                        .map_or_else(|_| url.to_owned(), |u| u.to_string()),
                    title: String::new(),
                });
                inner.active_id = Some("t1".to_owned());
            }
            return Ok(existing);
        }
        self.create_tab_inner(&mut inner, bounds, url)
    }

    /// Moves and resizes the active webview (creating it on first use) and shows it.
    pub fn set_bounds(&self, bounds: &PanelBounds, url: &str) -> Result<()> {
        let _ = self.ensure(bounds, url)?;
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.bounds = Some(*bounds);
        self.apply_layout(&inner)
    }

    /// Opens a new tab in the shared persistent profile and activates it.
    pub fn new_tab(&self, url: &str) -> Result<BrowserPanelState> {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let bounds = inner.bounds.unwrap_or(PanelBounds {
            x: PARKED,
            y: PARKED,
            width: 1024.0,
            height: 768.0,
        });
        let _ = self.create_tab_inner(&mut inner, &bounds, url)?;
        self.apply_layout(&inner)?;
        drop(inner);
        Ok(self.state())
    }

    /// Activates tab `id` and parks the previously active tab off-screen.
    pub fn switch_tab(&self, id: &str) -> Result<BrowserPanelState> {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if !inner.tabs.iter().any(|t| t.id == id) {
            return Err(panel_error(format!("tab not found: {id}")));
        }
        inner.active_id = Some(id.to_owned());
        self.apply_layout(&inner)?;
        drop(inner);
        Ok(self.state())
    }

    /// Closes tab `id` and activates the previous remaining tab if any.
    pub fn close_tab(&self, id: &str) -> Result<BrowserPanelState> {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(pos) = inner.tabs.iter().position(|t| t.id == id) else {
            return Ok(Self::state_from(&inner));
        };
        let removed = inner.tabs.remove(pos);
        if let Some(wv) = self.app.get_webview(&removed.label) {
            let _ = wv.close();
        }
        if inner.active_id.as_deref() == Some(id) {
            inner.active_id = inner.tabs.last().map(|t| t.id.clone());
        }
        self.apply_layout(&inner)?;
        drop(inner);
        Ok(self.state())
    }

    fn state_from(inner: &PanelInner) -> BrowserPanelState {
        let tabs = inner
            .tabs
            .iter()
            .map(|t| BrowserTabState {
                id: t.id.clone(),
                title: if t.title.is_empty() {
                    if t.url == "about:blank" || t.url.is_empty() {
                        "New tab".to_owned()
                    } else {
                        t.url.clone()
                    }
                } else {
                    t.title.clone()
                },
                url: t.url.clone(),
                loading: false,
                can_go_back: true,
                can_go_forward: true,
            })
            .collect();
        BrowserPanelState {
            tabs,
            active_id: inner.active_id.clone(),
            agent: None,
            emulated: None,
        }
    }

    /// Updates the stored URL for the active tab (after navigation).
    pub fn record_active_url(&self, url: &str) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(active_id) = inner.active_id.clone()
            && let Some(tab) = inner.tabs.iter_mut().find(|t| t.id == active_id)
        {
            url.clone_into(&mut tab.url);
        }
    }

    /// Performs a UI toolbar action matching Electron's `browser:ui` (`navigate`, `back`, `forward`, `reload`, `stop`,
    /// `new`, `switch`, `close`, `devtools`).
    pub fn ui_action(
        &self,
        action: &str,
        arg: Option<&str>,
        browser: &TauriBrowser<R>,
    ) -> Result<BrowserPanelState> {
        use archa_tools::BrowserControl;
        match action {
            "new" => self.new_tab(arg.unwrap_or("about:blank")),
            "switch" => {
                let id = arg.ok_or_else(|| panel_error("switch requires tab id"))?;
                self.switch_tab(id)
            }
            "close" => {
                let id = arg.map(ToOwned::to_owned).or_else(|| {
                    self.inner
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .active_id
                        .clone()
                });
                match id {
                    Some(tab_id) => self.close_tab(&tab_id),
                    None => Ok(self.state()),
                }
            }
            "navigate" => {
                let raw = arg.unwrap_or("").trim();
                if raw.is_empty() {
                    return Ok(self.state());
                }
                let url = address_to_url(raw);
                if self.webview().is_none() {
                    self.new_tab(&url)?;
                } else {
                    browser.navigate(&url).map_err(panel_error)?;
                    self.record_active_url(&url);
                }
                Ok(self.state())
            }
            "back" => {
                browser.back().map_err(panel_error)?;
                Ok(self.state())
            }
            "forward" => {
                browser.forward().map_err(panel_error)?;
                Ok(self.state())
            }
            "reload" => {
                browser.reload().map_err(panel_error)?;
                Ok(self.state())
            }
            "stop" => Ok(self.state()),
            "devtools" => {
                if let Some(wv) = self.webview() {
                    wv.open_devtools();
                }
                Ok(self.state())
            }
            other => Err(panel_error(format!("unknown browser ui action: {other}"))),
        }
    }

    /// Takes the view away from the person without stopping it: it is parked far outside the window, still
    /// "visible" to WebView2, so it keeps rendering and the agent can still take screenshots and click (a view hidden
    /// with `Webview::hide` stops answering `Page.captureScreenshot`, see docs/blueprint/cdp-spike.md, risk 5).
    /// No-op before the webview exists.
    pub fn hide(&self) -> Result<()> {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.bounds = None;
        self.apply_layout(&inner)?;
        if let Some(w) = self.app.get_webview(TauriBrowser::<R>::WEBVIEW_LABEL) {
            w.set_position(LogicalPosition::new(PARKED, PARKED))
                .map_err(panel_error)?;
        }
        Ok(())
    }
}
