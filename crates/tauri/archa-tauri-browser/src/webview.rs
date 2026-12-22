use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use archa_tools::{BrowserControl, Result as ToolResult, ToolError};
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime, Webview};

use crate::cdp::{CdpCommand, CdpTransport};
use crate::control::CdpBrowser;
use crate::{EventLog, Result};

/// CDP events the transport records from the moment it is created.
pub const WATCHED_EVENTS: &[&str] = &[
    "Page.loadEventFired",
    "Page.frameNavigated",
    "Target.attachedToTarget",
    "Target.detachedFromTarget",
    "Runtime.consoleAPICalled",
    "Runtime.exceptionThrown",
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
        Ok(Self {
            webview,
            log,
            timeout: Mutex::new(DEFAULT_TIMEOUT),
            tokens: Mutex::new(tokens),
        })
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

    fn call(&self, session: Option<&str>, command: &CdpCommand) -> Result<Value> {
        #[cfg(windows)]
        return crate::native::call(
            &self.webview,
            session,
            command.method,
            &command.params,
            *self.timeout.lock().unwrap_or_else(PoisonError::into_inner),
        );
        #[cfg(not(windows))]
        {
            let _ = (session, command);
            Err(crate::BrowserError::Unsupported(
                "native CDP is implemented for WebView2 (Windows) only",
            ))
        }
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
}

impl<R: Runtime> TauriBrowser<R> {
    /// Label of the child webview that hosts the in-app browser (a second webview inside the main window).
    pub const WEBVIEW_LABEL: &'static str = "browser";

    pub fn new(app: AppHandle<R>) -> Self {
        Self {
            app,
            active_label: Mutex::new(Self::WEBVIEW_LABEL.to_owned()),
            attached: Mutex::new(None),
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
    pub fn control(&self) -> ToolResult<Arc<CdpBrowser<WebviewCdp<R>>>> {
        let label = self
            .active_label
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let mut attached = self.attached.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((attached_label, existing)) = attached.as_ref()
            && attached_label == &label
            && self.app.get_webview(&label).is_some()
        {
            return Ok(Arc::clone(existing));
        }
        let webview = self
            .app
            .get_webview(&label)
            .or_else(|| self.app.get_webview(Self::WEBVIEW_LABEL))
            .ok_or(ToolError::BrowserUnavailable)?;
        let actual_label = webview.label().to_owned();
        let control = Arc::new(CdpBrowser::new(WebviewCdp::attach(webview)?));
        *attached = Some((actual_label, Arc::clone(&control)));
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
        self.control()?.run_action(action, input)
    }
}
