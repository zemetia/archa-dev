use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use archa_tools::{BrowserControl, Result as ToolResult, ToolError};
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime, Webview};

use crate::cdp::{CdpCommand, CdpTransport};
use crate::control::CdpBrowser;
use crate::{EventLog, Result};

/// Host-side tab operations delegated from `TauriBrowser::run_action("tabs", input)`.
pub trait BrowserPanelHost: Send + Sync {
    fn tabs_action(&self, input: &Value) -> ToolResult<Value>;
}

/// CDP events the transport records from the moment it is created.
pub const WATCHED_EVENTS: &[&str] = &[
    "Page.loadEventFired",
    "Page.frameNavigated",
    "Target.attachedToTarget",
    "Target.detachedFromTarget",
    "Runtime.consoleAPICalled",
    "Runtime.exceptionThrown",
    "Network.requestWillBeSent",
    "Network.responseReceived",
];

/// How long one CDP call may take by default.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(20);

/// CDP over a Tauri webview.
///
/// Windows: WebView2's native `CallDevToolsProtocolMethod` (no open port, no extra process), see `native.rs`.
/// Other platforms: every call reports `Unsupported`.
pub struct WebviewCdp<R: Runtime> {
    webview: Webview<R>,
    log: Arc<EventLog>,
    timeout: Mutex<Duration>,
    tokens: Mutex<Vec<(&'static str, i64)>>,
}

impl<R: Runtime> WebviewCdp<R> {
    /// Attaches to `webview` and starts recording [`WATCHED_EVENTS`].
    pub fn attach(webview: Webview<R>) -> Result<Self> {
        let log = Arc::new(EventLog::default());
        #[cfg(windows)]
        let tokens = crate::native::subscribe(&webview, WATCHED_EVENTS, &log)?;
        #[cfg(not(windows))]
        let tokens = Vec::new();
        let cdp = Self {
            webview,
            log,
            timeout: Mutex::new(DEFAULT_TIMEOUT),
            tokens: Mutex::new(tokens),
        };
        // Enable Network domain early so initial page requests are captured for `source: "network"`.
        let _ = cdp.send_dynamic("Network.enable", &serde_json::json!({}));
        Ok(cdp)
    }

    #[must_use]
    pub fn label(&self) -> &str {
        self.webview.label()
    }

    #[must_use]
    pub fn webview(&self) -> &Webview<R> {
        &self.webview
    }

    /// Makes this webview behave as if the screen were `scale` times 100% (`None`: follow the real monitor).
    /// Test aid for DPI handling.
    pub fn force_scale(&self, scale: Option<f64>) -> Result<f64> {
        #[cfg(windows)]
        return crate::native::force_scale(&self.webview, scale);
        #[cfg(not(windows))]
        {
            let _ = scale;
            Err(crate::BrowserError::Unsupported("rasterization scale"))
        }
    }

    /// Changes how long a call may take before it fails (a hidden webview may never answer a screenshot).
    pub fn set_timeout(&self, timeout: Duration) {
        *self.timeout.lock().unwrap_or_else(PoisonError::into_inner) = timeout;
    }

    fn call_method(&self, session: Option<&str>, method: &str, params: &Value) -> Result<Value> {
        #[cfg(windows)]
        return crate::native::call(
            &self.webview,
            session,
            method,
            params,
            *self.timeout.lock().unwrap_or_else(PoisonError::into_inner),
        );
        #[cfg(not(windows))]
        {
            let _ = (session, method, params);
            Err(crate::BrowserError::Unsupported(
                "native CDP is implemented for WebView2 (Windows) only",
            ))
        }
    }

    fn call(&self, session: Option<&str>, command: &CdpCommand) -> Result<Value> {
        self.call_method(session, command.method, &command.params)
    }
}

impl<R: Runtime> Drop for WebviewCdp<R> {
    fn drop(&mut self) {
        let tokens = std::mem::take(
            self.tokens
                .get_mut()
                .unwrap_or_else(PoisonError::into_inner),
        );
        #[cfg(windows)]
        crate::native::unsubscribe(&self.webview, tokens);
        #[cfg(not(windows))]
        let _ = tokens;
    }
}

impl<R: Runtime> CdpTransport for WebviewCdp<R> {
    fn send(&self, command: &CdpCommand) -> Result<Value> {
        self.call(None, command)
    }

    fn send_dynamic(&self, method: &str, params: &Value) -> Result<Value> {
        self.call_method(None, method, params)
    }

    fn send_to_session(&self, session_id: &str, command: &CdpCommand) -> Result<Value> {
        self.call(Some(session_id), command)
    }

    fn events(&self) -> Option<Arc<EventLog>> {
        Some(Arc::clone(&self.log))
    }
}

type AttachedBrowser<R> = (String, Arc<CdpBrowser<WebviewCdp<R>>>);

/// The `BrowserControl` the desktop shell injects into `archa-api`. It looks the browser webview up on every call, so
/// it can be injected at startup, before that webview exists; until then calls fail with `BrowserUnavailable`.
pub struct TauriBrowser<R: Runtime> {
    app: AppHandle<R>,
    active_label: Mutex<String>,
    attached: Mutex<Option<AttachedBrowser<R>>>,
    panel_host: Mutex<Option<Weak<dyn BrowserPanelHost>>>,
    downloads_dir: Mutex<Option<PathBuf>>,
}

impl<R: Runtime> TauriBrowser<R> {
    /// Label of the child webview that hosts the in-app browser (a second webview inside the main window).
    pub const WEBVIEW_LABEL: &'static str = "browser";

    pub fn new(app: AppHandle<R>) -> Self {
        Self {
            app,
            active_label: Mutex::new(Self::WEBVIEW_LABEL.to_owned()),
            attached: Mutex::new(None),
            panel_host: Mutex::new(None),
            downloads_dir: Mutex::new(None),
        }
    }

    /// Registers the panel host (`Weak` to avoid reference cycles) for `tabs` agent tool actions.
    pub fn set_panel_host(&self, host: Weak<dyn BrowserPanelHost>) {
        *self
            .panel_host
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(host);
    }

    /// Sets the default directory used by `download` actions.
    pub fn set_downloads_dir(&self, dir: PathBuf) {
        *self
            .downloads_dir
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(dir.clone());
        if let Some((_, existing)) = self
            .attached
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            existing.set_downloads_dir(dir);
        }
    }

    /// Clears snapshot refs only if `label` matches the currently attached tab (never wipes active tab refs
    /// when a background tab navigates). Uses `try_lock` so it can never deadlock if called from a UI callback.
    pub fn clear_refs_for_label(&self, label: &str) {
        if let Ok(guard) = self.attached.try_lock()
            && let Some((attached_label, existing)) = guard.as_ref()
            && attached_label == label
        {
            existing.clear_refs();
        }
    }

    /// Updates which tab webview `BrowserControl` targets.
    pub fn set_active_label(&self, label: impl Into<String>) {
        let next = label.into();
        let mut current = self
            .active_label
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if *current != next {
            *current = next;
            *self.attached.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
    }

    /// The agent-facing browser over the live active tab's webview, attached once per tab and reused.
    ///
    /// **Deadlock rule:** NEVER hold `self.attached` while calling `WebviewCdp::attach`, which does a
    /// synchronous round-trip to the WebView2 UI thread.
    pub fn control(&self) -> ToolResult<Arc<CdpBrowser<WebviewCdp<R>>>> {
        let label = self
            .active_label
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        {
            let attached = self.attached.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((attached_label, existing)) = attached.as_ref()
                && attached_label == &label
                && self.app.get_webview(&label).is_some()
            {
                return Ok(Arc::clone(existing));
            }
        }
        // Attach outside any mutex so UI-thread callbacks can never deadlock against `self.attached`.
        let webview = self
            .app
            .get_webview(&label)
            .or_else(|| self.app.get_webview(Self::WEBVIEW_LABEL))
            .ok_or(ToolError::BrowserUnavailable)?;
        let actual_label = webview.label().to_owned();
        let control = Arc::new(CdpBrowser::new(WebviewCdp::attach(webview)?));
        if let Some(dir) = self
            .downloads_dir
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            control.set_downloads_dir(dir);
        }
        let still_active = self
            .active_label
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if still_active == label {
            let mut attached = self.attached.lock().unwrap_or_else(PoisonError::into_inner);
            *attached = Some((actual_label, Arc::clone(&control)));
        }
        Ok(control)
    }
}

impl<R: Runtime> BrowserControl for TauriBrowser<R> {
    fn navigate(&self, url: &str) -> ToolResult<()> {
        self.control()?.navigate(url)
    }

    fn click(&self, selector: &str) -> ToolResult<()> {
        self.control()?.click(selector)
    }

    fn type_text(&self, selector: &str, text: &str) -> ToolResult<()> {
        self.control()?.type_text(selector, text)
    }

    fn screenshot(&self, full_page: bool) -> ToolResult<Vec<u8>> {
        self.control()?.screenshot(full_page)
    }

    fn read_source(&self) -> ToolResult<String> {
        self.control()?.read_source()
    }

    fn click_at(&self, x: f64, y: f64) -> ToolResult<()> {
        self.control()?.click_at(x, y)
    }

    fn press_key(&self, key: &str) -> ToolResult<()> {
        self.control()?.press_key(key)
    }

    fn back(&self) -> ToolResult<()> {
        self.control()?.back()
    }

    fn forward(&self) -> ToolResult<()> {
        self.control()?.forward()
    }

    fn reload(&self) -> ToolResult<()> {
        self.control()?.reload()
    }

    fn run_action(&self, action: &str, input: &Value) -> ToolResult<Value> {
        if action == "tabs" {
            let host = self
                .panel_host
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
                .and_then(Weak::upgrade)
                .ok_or(ToolError::BrowserUnavailable)?;
            return host.tabs_action(input);
        }
        self.control()?.run_action(action, input)
    }
}
