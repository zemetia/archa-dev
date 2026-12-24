use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use archa_tools::{Result as ToolResult, ToolError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::webview::WebviewBuilder;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Runtime, Webview, WebviewUrl};

use crate::cdp::CdpTransport;
use crate::url::{address_to_url, normalize_navigation_url};
use crate::{BrowserError, BrowserPanelHost, BrowserProfile, Result, TauriBrowser};

/// Maximum concurrent browser tabs (prevents runaway popup loops from exhausting WebView2 processes).
pub const MAX_TABS: usize = 16;
/// Bounded queue capacity for native COM callback events dispatched off the UI thread.
const EVENT_QUEUE_CAPACITY: usize = 64;

/// Events forwarded from native WebView2 COM handlers in `native.rs` to `BrowserPanel`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeTabEvent {
    NewWindowRequested {
        url: String,
    },
    NavigationStarting {
        url: String,
    },
    NavigationCompleted {
        url: String,
        is_success: bool,
    },
    HistoryChanged {
        url: String,
        can_go_back: bool,
        can_go_forward: bool,
    },
    TitleChanged {
        title: String,
    },
}

/// RAII guard that removes WebView2 COM event handlers when a tab closes or `BrowserPanel` drops.
struct TabHandlerGuard<R: Runtime> {
    #[cfg(windows)]
    webview: Webview<R>,
    #[cfg(windows)]
    tokens: crate::native::WebviewEventTokens,
    #[cfg(not(windows))]
    _phantom: std::marker::PhantomData<R>,
}

impl<R: Runtime> Drop for TabHandlerGuard<R> {
    fn drop(&mut self) {
        #[cfg(windows)]
        crate::native::detach_tab_handlers(&self.webview, self.tokens);
    }
}

type StateListener = Arc<dyn Fn(&BrowserPanelState) + Send + Sync>;
type NavStartListener = Arc<dyn Fn(&str) + Send + Sync>;
type ActiveLabelListener = Arc<dyn Fn(&str) + Send + Sync>;
type TabIdentity = (String, String);
type QueuedEvent = (String, String, NativeTabEvent);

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
    loading: bool,
    can_go_back: bool,
    can_go_forward: bool,
}

impl TabRecord {
    fn new(id: String, label: String, url: String) -> Self {
        Self {
            id,
            label,
            url,
            title: String::new(),
            loading: false,
            can_go_back: false,
            can_go_forward: false,
        }
    }

    fn to_state(&self, live_url: Option<String>) -> BrowserTabState {
        let url = live_url.unwrap_or_else(|| self.url.clone());
        let title = if self.title.is_empty() {
            if url == "about:blank" || url.is_empty() {
                "New tab".to_owned()
            } else {
                url.clone()
            }
        } else {
            self.title.clone()
        };
        BrowserTabState {
            id: self.id.clone(),
            title,
            url,
            loading: self.loading,
            can_go_back: self.can_go_back,
            can_go_forward: self.can_go_forward,
        }
    }
}

#[derive(Default)]
struct PanelInner {
    tabs: Vec<TabRecord>,
    active_id: Option<String>,
    bounds: Option<PanelBounds>,
    seq: u64,
}

impl PanelInner {
    /// Allocates a monotonically unique tab id and webview label so closing tab 1 never collides with a later tab.
    fn next_tab_identity(&mut self) -> (String, String) {
        self.seq += 1;
        let id = format!("t{}", self.seq);
        let label = format!("browser-{id}");
        (id, label)
    }

    fn active_label(&self) -> Option<&str> {
        let active = self.active_id.as_deref()?;
        self.tabs
            .iter()
            .find(|t| t.id == active)
            .map(|t| t.label.as_str())
    }

    fn state_snapshot(&self) -> BrowserPanelState {
        BrowserPanelState {
            tabs: self.tabs.iter().map(|t| t.to_state(None)).collect(),
            active_id: self.active_id.clone(),
            agent: None,
            emulated: None,
        }
    }
}

/// The in-app browser as one or more child webviews inside the main window, all sharing the same persistent
/// profile (`data_directory`) so cookies and logins survive across tabs, windows, and restarts.
pub struct BrowserPanel<R: Runtime> {
    app: AppHandle<R>,
    profile: BrowserProfile,
    inner: Mutex<PanelInner>,
    guards: Mutex<HashMap<String, TabHandlerGuard<R>>>,
    on_state_change: Mutex<Option<StateListener>>,
    on_navigation_start: Mutex<Option<NavStartListener>>,
    on_active_change: Mutex<Option<ActiveLabelListener>>,
    event_tx: Mutex<Option<mpsc::SyncSender<QueuedEvent>>>,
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
            guards: Mutex::new(HashMap::new()),
            on_state_change: Mutex::new(None),
            on_navigation_start: Mutex::new(None),
            on_active_change: Mutex::new(None),
            event_tx: Mutex::new(None),
        }
    }

    /// Starts the single bounded background event dispatcher thread so COM callbacks on the UI thread
    /// only `try_send` into a channel and never block on `inner.lock()` or spawn unbounded threads per popup.
    pub fn bind_self(self: &Arc<Self>) {
        let mut slot = self.event_tx.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel::<QueuedEvent>(EVENT_QUEUE_CAPACITY);
        let weak = Arc::downgrade(self);
        let _ = std::thread::Builder::new()
            .name("archa-browser-events".to_owned())
            .spawn(move || {
                while let Ok((tab_id, tab_label, ev)) = rx.recv() {
                    let Some(panel) = weak.upgrade() else {
                        break;
                    };
                    panel.handle_native_event(&tab_id, &tab_label, ev);
                }
            });
        *slot = Some(tx);
    }

    /// Registers a listener invoked whenever native tab events update `BrowserPanelState`.
    pub fn set_on_state_change(&self, listener: StateListener) {
        *self
            .on_state_change
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(listener);
    }

    /// Registers a listener invoked on `NavigationStarting` with the navigating tab's webview label
    /// (used to clear snapshot refs only for that tab).
    pub fn set_on_navigation_start(&self, listener: NavStartListener) {
        *self
            .on_navigation_start
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(listener);
    }

    /// Registers a listener invoked whenever the active tab webview label changes (`new`/`switch`/`close`).
    pub fn set_on_active_change(&self, listener: ActiveLabelListener) {
        *self
            .on_active_change
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(listener);
    }

    fn notify_active_label(&self) {
        let label = self.active_label();
        if let Some(cb) = self
            .on_active_change
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            cb(&label);
        }
    }

    fn emit_state(&self) {
        let state = self.state();
        if let Some(cb) = self
            .on_state_change
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            cb(&state);
        }
    }

    fn handle_native_event(&self, tab_id: &str, tab_label: &str, event: NativeTabEvent) {
        match event {
            NativeTabEvent::NewWindowRequested { url } => {
                // Runs on the single background dispatcher thread (never on the COM UI thread).
                if let Ok(state) = self.new_tab(&url)
                    && let Some(cb) = self
                        .on_state_change
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .clone()
                {
                    cb(&state);
                }
            }
            NativeTabEvent::NavigationStarting { url } => {
                {
                    let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
                    if let Some(tab) = inner.tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.loading = true;
                        if !url.is_empty() {
                            tab.url = url;
                        }
                    }
                }
                if let Some(cb) = self
                    .on_navigation_start
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone()
                {
                    cb(tab_label);
                }
                self.emit_state();
            }
            NativeTabEvent::NavigationCompleted { url, is_success: _ } => {
                {
                    let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
                    if let Some(tab) = inner.tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.loading = false;
                        if !url.is_empty() {
                            tab.url = url;
                        }
                    }
                }
                self.emit_state();
            }
            NativeTabEvent::HistoryChanged {
                url,
                can_go_back,
                can_go_forward,
            } => {
                {
                    let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
                    if let Some(tab) = inner.tabs.iter_mut().find(|t| t.id == tab_id) {
                        if !url.is_empty() {
                            tab.url = url;
                        }
                        tab.can_go_back = can_go_back;
                        tab.can_go_forward = can_go_forward;
                    }
                }
                self.emit_state();
            }
            NativeTabEvent::TitleChanged { title } => {
                {
                    let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
                    if let Some(tab) = inner.tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.title = title;
                    }
                }
                self.emit_state();
            }
        }
    }

    /// Attaches WebView2 COM event handlers outside `inner` Mutex so UI-thread callbacks can never deadlock.
    fn attach_handlers_outside_lock(&self, tab_id: &str, tab_label: &str, webview: &Webview<R>) {
        #[cfg(windows)]
        {
            let tx = self
                .event_tx
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            let tid = tab_id.to_owned();
            let tlabel = tab_label.to_owned();
            let on_event: Arc<dyn Fn(NativeTabEvent) + Send + Sync> = Arc::new(move |ev| {
                // Non-blocking try_send: COM callback on UI thread NEVER waits on a mutex or blocks.
                if let Some(tx) = &tx {
                    let _ = tx.try_send((tid.clone(), tlabel.clone(), ev));
                }
            });
            if let Ok(tokens) = crate::native::attach_tab_handlers(webview, on_event) {
                self.guards
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(
                        tab_id.to_owned(),
                        TabHandlerGuard {
                            webview: webview.clone(),
                            tokens,
                        },
                    );
            }
        }
        #[cfg(not(windows))]
        let _ = (tab_id, tab_label, webview);
    }

    #[must_use]
    pub fn profile(&self) -> &BrowserProfile {
        &self.profile
    }

    /// Label of the active tab's webview (defaults to `TauriBrowser::WEBVIEW_LABEL` before any tab exists).
    #[must_use]
    pub fn active_label(&self) -> String {
        let guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        guard.active_label().map_or_else(
            || TauriBrowser::<R>::WEBVIEW_LABEL.to_owned(),
            ToOwned::to_owned,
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
                let live_url = self
                    .app
                    .get_webview(&t.label)
                    .and_then(|w| w.url().ok())
                    .map(|u| u.to_string());
                t.to_state(live_url)
            })
            .collect();
        BrowserPanelState {
            tabs,
            active_id: guard.active_id.clone(),
            agent: None,
            emulated: None,
        }
    }

    /// Creates the child webview under `inner` lock and returns `(id, label, webview)` so callers
    /// can attach COM event handlers AFTER dropping `inner` (prevents UI-thread deadlock).
    fn create_tab_inner(
        &self,
        inner: &mut PanelInner,
        bounds: &PanelBounds,
        url: &str,
    ) -> Result<(String, String, Webview<R>)> {
        if inner.tabs.len() >= MAX_TABS {
            return Err(panel_error(format!(
                "maximum tab limit ({MAX_TABS}) reached"
            )));
        }
        let window = self
            .app
            .get_window(Self::HOST_WINDOW)
            .ok_or_else(|| panel_error("main window not found"))?;
        std::fs::create_dir_all(&self.profile.data_dir).map_err(panel_error)?;
        let trimmed = url.trim();
        let normalized = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("about:blank") {
            "about:blank".to_owned()
        } else {
            normalize_navigation_url(trimmed).map_err(panel_error)?
        };
        let parsed = normalized.parse().map_err(panel_error)?;
        let (id, label) = inner.next_tab_identity();
        let builder = WebviewBuilder::new(label.clone(), WebviewUrl::External(parsed))
            .data_directory(self.profile.data_dir.clone())
            .on_navigation(|target| {
                let s = target.as_str();
                s == "about:blank" || normalize_navigation_url(s).is_ok()
            });
        let webview = window
            .add_child(
                builder,
                LogicalPosition::new(bounds.x, bounds.y),
                LogicalSize::new(bounds.width, bounds.height),
            )
            .map_err(panel_error)?;
        inner
            .tabs
            .push(TabRecord::new(id.clone(), label.clone(), normalized));
        inner.active_id = Some(id.clone());
        Ok((id, label, webview))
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

    fn ensure_locked(
        &self,
        inner: &mut PanelInner,
        bounds: &PanelBounds,
        url: &str,
    ) -> Result<(Webview<R>, Option<TabIdentity>)> {
        inner.bounds = Some(*bounds);
        if let Some(active_id) = inner.active_id.clone()
            && let Some(tab) = inner.tabs.iter().find(|t| t.id == active_id)
            && let Some(existing) = self.app.get_webview(&tab.label)
        {
            return Ok((existing, None));
        }
        if let Some(existing) = self.app.get_webview(TauriBrowser::<R>::WEBVIEW_LABEL) {
            if inner.tabs.is_empty() {
                inner.seq = inner.seq.max(1);
                inner.tabs.push(TabRecord::new(
                    "t1".to_owned(),
                    TauriBrowser::<R>::WEBVIEW_LABEL.to_owned(),
                    existing
                        .url()
                        .map_or_else(|_| url.to_owned(), |u| u.to_string()),
                ));
                inner.active_id = Some("t1".to_owned());
            }
            return Ok((existing, None));
        }
        let (id, label, wv) = self.create_tab_inner(inner, bounds, url)?;
        Ok((wv, Some((id, label))))
    }

    /// Creates the first webview at `bounds` showing `url` (or returns the active one).
    /// Its data directory is the profile's, so cookies and logins live apart from the UI webview and survive restarts.
    pub fn ensure(&self, bounds: &PanelBounds, url: &str) -> Result<Webview<R>> {
        let (wv, created) = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            self.ensure_locked(&mut inner, bounds, url)?
        };
        if let Some((id, label)) = created {
            self.attach_handlers_outside_lock(&id, &label, &wv);
            self.notify_active_label();
        }
        Ok(wv)
    }

    /// Moves and resizes the active webview (creating it on first use) and shows it atomically under one lock.
    pub fn set_bounds(&self, bounds: &PanelBounds, url: &str) -> Result<()> {
        let (wv, created) = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            let (wv, created) = self.ensure_locked(&mut inner, bounds, url)?;
            inner.bounds = Some(*bounds);
            self.apply_layout(&inner)?;
            (wv, created)
        };
        if let Some((id, label)) = created {
            self.attach_handlers_outside_lock(&id, &label, &wv);
            self.notify_active_label();
        }
        Ok(())
    }

    /// Opens a new tab in the shared persistent profile and activates it.
    pub fn new_tab(&self, url: &str) -> Result<BrowserPanelState> {
        let (id, label, wv) = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            let bounds = inner.bounds.unwrap_or(PanelBounds {
                x: PARKED,
                y: PARKED,
                width: 1024.0,
                height: 768.0,
            });
            let (id, label, wv) = self.create_tab_inner(&mut inner, &bounds, url)?;
            self.apply_layout(&inner)?;
            (id, label, wv)
        };
        // CRITICAL: attach WebView2 COM handlers AFTER dropping `inner` lock (prevents UI-thread deadlock).
        self.attach_handlers_outside_lock(&id, &label, &wv);
        self.notify_active_label();
        Ok(self.state())
    }

    /// Activates tab `id` and parks the previously active tab off-screen.
    pub fn switch_tab(&self, id: &str) -> Result<BrowserPanelState> {
        {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            if !inner.tabs.iter().any(|t| t.id == id) {
                return Err(panel_error(format!("tab not found: {id}")));
            }
            inner.active_id = Some(id.to_owned());
            self.apply_layout(&inner)?;
        }
        self.notify_active_label();
        Ok(self.state())
    }

    /// Closes tab `id` and activates the previous remaining tab if any.
    pub fn close_tab(&self, id: &str) -> Result<BrowserPanelState> {
        let removed_label = {
            let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(pos) = inner.tabs.iter().position(|t| t.id == id) else {
                return Ok(inner.state_snapshot());
            };
            let removed = inner.tabs.remove(pos);
            if inner.active_id.as_deref() == Some(id) {
                inner.active_id = inner.tabs.last().map(|t| t.id.clone());
            }
            self.apply_layout(&inner)?;
            removed.label
        };
        // Drop COM event handler guard BEFORE closing the webview (outside `inner` lock).
        self.guards
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        if let Some(wv) = self.app.get_webview(&removed_label) {
            let _ = wv.close();
        }
        self.notify_active_label();
        Ok(self.state())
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

    /// Updates tab navigation metadata (called from navigation/title/history hooks or tests).
    pub fn update_active_meta(
        &self,
        title: Option<&str>,
        loading: Option<bool>,
        can_go_back: Option<bool>,
        can_go_forward: Option<bool>,
    ) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(active_id) = inner.active_id.clone()
            && let Some(tab) = inner.tabs.iter_mut().find(|t| t.id == active_id)
        {
            if let Some(t) = title {
                t.clone_into(&mut tab.title);
            }
            if let Some(l) = loading {
                tab.loading = l;
            }
            if let Some(b) = can_go_back {
                tab.can_go_back = b;
            }
            if let Some(f) = can_go_forward {
                tab.can_go_forward = f;
            }
        }
    }

    /// Queries the live active tab's navigation history via CDP and updates `can_go_back`, `can_go_forward`,
    /// and `url` so the toolbar buttons reflect actual history state rather than static defaults.
    pub fn refresh_active_history(&self, browser: &TauriBrowser<R>) {
        if let Ok(control) = browser.control()
            && let Ok(history) = control
                .transport()
                .send(&crate::cdp::page::get_navigation_history())
        {
            let idx = history["currentIndex"].as_i64().unwrap_or(0);
            let len = history["entries"]
                .as_array()
                .map_or(0_i64, |arr| i64::try_from(arr.len()).unwrap_or(i64::MAX));
            let can_back = idx > 0;
            let can_forward = idx + 1 < len;
            self.update_active_meta(None, Some(false), Some(can_back), Some(can_forward));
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
                let _ = self.switch_tab(id)?;
                self.refresh_active_history(browser);
                Ok(self.state())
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
                let url = address_to_url(raw).map_err(panel_error)?;
                if self.webview().is_none() {
                    self.new_tab(&url)?;
                } else {
                    browser.navigate(&url).map_err(panel_error)?;
                    self.record_active_url(&url);
                    self.refresh_active_history(browser);
                }
                Ok(self.state())
            }
            "back" => {
                browser.back().map_err(panel_error)?;
                self.refresh_active_history(browser);
                Ok(self.state())
            }
            "forward" => {
                browser.forward().map_err(panel_error)?;
                self.refresh_active_history(browser);
                Ok(self.state())
            }
            "reload" => {
                browser.reload().map_err(panel_error)?;
                self.refresh_active_history(browser);
                Ok(self.state())
            }
            "stop" => Ok(self.state()),
            "devtools" => {
                #[cfg(debug_assertions)]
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

    /// Processes a native event for `tab_id`/`tab_label` (callable from tests or dispatcher thread).
    pub fn dispatch_native_event(&self, tab_id: &str, tab_label: &str, event: NativeTabEvent) {
        self.handle_native_event(tab_id, tab_label, event);
    }
}

impl<R: Runtime> BrowserPanelHost for BrowserPanel<R> {
    fn tabs_action(&self, input: &Value) -> ToolResult<Value> {
        let op = input.get("op").and_then(Value::as_str).unwrap_or("list");
        let state =
            match op {
                "list" | "panel" => self.state(),
                "new" => {
                    let url = input
                        .get("url")
                        .and_then(Value::as_str)
                        .unwrap_or("about:blank");
                    self.new_tab(url)?
                }
                "switch" => {
                    let id = input.get("tabId").and_then(Value::as_str).ok_or_else(|| {
                        ToolError::Browser("tabs switch requires tabId".to_owned())
                    })?;
                    self.switch_tab(id)?
                }
                "close" => {
                    let id = input.get("tabId").and_then(Value::as_str).ok_or_else(|| {
                        ToolError::Browser("tabs close requires tabId".to_owned())
                    })?;
                    self.close_tab(id)?
                }
                other => {
                    return Err(ToolError::Browser(format!("unknown tabs op `{other}`")));
                }
            };
        let mut lines = vec![format!("{} tab(s):", state.tabs.len())];
        for t in &state.tabs {
            let mark = if state.active_id.as_deref() == Some(t.id.as_str()) {
                "*"
            } else {
                " "
            };
            lines.push(format!("  {mark} {}  {}  {}", t.id, t.title, t.url));
        }
        self.emit_state();
        Ok(json!({
            "ok": true,
            "op": op,
            "text": lines.join("\n"),
            "state": state
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_tab_identities_never_collide_after_close_and_defaults_are_honest() {
        let mut inner = PanelInner::default();
        let (id1, lbl1) = inner.next_tab_identity();
        let (id2, lbl2) = inner.next_tab_identity();
        inner.tabs.push(TabRecord::new(
            id1.clone(),
            lbl1.clone(),
            "about:blank".into(),
        ));
        inner.tabs.push(TabRecord::new(
            id2.clone(),
            lbl2.clone(),
            "https://example.com".into(),
        ));
        inner.active_id = Some(id2);

        // Close first tab, open third tab -> label must NEVER collide with lbl1 or lbl2.
        inner.tabs.retain(|t| t.id != id1);
        let (id3, lbl3) = inner.next_tab_identity();
        assert_ne!(lbl3, lbl1);
        assert_ne!(lbl3, lbl2);
        inner
            .tabs
            .push(TabRecord::new(id3, lbl3, "https://archa.dev".into()));

        let snap = inner.state_snapshot();
        assert_eq!(snap.tabs.len(), 2);
        assert!(!snap.tabs[0].loading);
        assert!(!snap.tabs[0].can_go_back);
        assert!(!snap.tabs[0].can_go_forward);
    }
}
