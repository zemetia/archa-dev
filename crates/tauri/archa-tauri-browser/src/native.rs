//! The only module with `unsafe`: the WebView2 COM calls behind `CallDevToolsProtocolMethod`.
//!
//! Threading rule of WebView2: every COM object lives on the UI thread. So nothing here keeps a COM pointer; each call
//! is a closure handed to `Webview::with_webview`, which runs it on the UI thread, and the answer comes back over a
//! channel to the (non-UI) thread that asked. Callers therefore must never run on the UI thread themselves.
#![allow(unsafe_code)]

use std::sync::{Arc, mpsc};
use std::time::Duration;

use serde_json::Value;
use tauri::{Runtime, Webview};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_11, ICoreWebView2Controller3,
    ICoreWebView2DevToolsProtocolEventReceivedEventArgs2,
};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
    take_pwstr,
};
use windows_core::{HSTRING, Interface, PWSTR};

use crate::{BrowserError, CdpEvent, EventLog, Result};

/// How long a CDP call may take before the caller gives up (also what a call made *from* the UI thread costs).
pub const CALL_TIMEOUT: Duration = Duration::from_secs(20);

fn cdp(e: impl std::fmt::Display) -> BrowserError {
    BrowserError::Cdp(e.to_string())
}

/// Runs `job` on the webview's UI thread and waits for the `Result` it sends.
fn on_ui_thread<R: Runtime, T: Send + 'static>(
    webview: &Webview<R>,
    timeout: Duration,
    job: impl FnOnce(tauri::webview::PlatformWebview, mpsc::Sender<Result<T>>) + Send + 'static,
) -> Result<T> {
    let (tx, rx) = mpsc::channel();
    webview
        .with_webview(move |platform| job(platform, tx))
        .map_err(cdp)?;
    rx.recv_timeout(timeout).map_err(|_| {
        BrowserError::Cdp(
            "no answer from WebView2 in time (never call this from the UI thread)".to_owned(),
        )
    })?
}

/// One CDP call. `session` addresses an attached target (see `Target.setAutoAttach`), `None` the page itself.
pub fn call<R: Runtime>(
    webview: &Webview<R>,
    session: Option<&str>,
    method: &str,
    params: &Value,
    timeout: Duration,
) -> Result<Value> {
    let method = HSTRING::from(method);
    let params = HSTRING::from(params.to_string());
    let session = session.map(HSTRING::from);
    let json = on_ui_thread(webview, timeout, move |platform, tx| {
        let failed = tx.clone();
        if let Err(e) = start_call(&platform, session.as_ref(), &method, &params, tx) {
            let _ = failed.send(Err(cdp(e)));
        }
    })?;
    serde_json::from_str(&json).map_err(cdp)
}

fn start_call(
    platform: &tauri::webview::PlatformWebview,
    session: Option<&HSTRING>,
    method: &HSTRING,
    params: &HSTRING,
    tx: mpsc::Sender<Result<String>>,
) -> windows_core::Result<()> {
    // SAFETY: we are on the UI thread (inside `with_webview`); the interface pointers are valid for this call and the
    // handler owns everything it needs.
    unsafe {
        let core = platform.controller().CoreWebView2()?;
        let handler =
            CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, json| {
                let _ = tx.send(result.map(|()| json).map_err(|e| cdp(e.message())));
                Ok(())
            }));
        match session {
            None => core.CallDevToolsProtocolMethod(method, params, &handler),
            Some(id) => core
                .cast::<ICoreWebView2_11>()?
                .CallDevToolsProtocolMethodForSession(id, method, params, &handler),
        }
    }
}

/// Starts delivering `events` (for example `Page.loadEventFired`) into `log`. Call once per webview.
/// Returns `(event_name, token)` pairs so callers can detach listeners with [`unsubscribe`] on drop.
pub fn subscribe<R: Runtime>(
    webview: &Webview<R>,
    events: &'static [&'static str],
    log: &Arc<EventLog>,
) -> Result<Vec<(&'static str, i64)>> {
    let log = Arc::clone(log);
    on_ui_thread(webview, CALL_TIMEOUT, move |platform, tx| {
        let _ = tx.send(register(&platform, events, &log).map_err(cdp));
    })
}

/// Removes previously registered CDP event listeners so detached tabs release their `EventLog` and COM handlers.
pub fn unsubscribe<R: Runtime>(webview: &Webview<R>, tokens: Vec<(&'static str, i64)>) {
    if tokens.is_empty() {
        return;
    }
    let _ = webview.with_webview(move |platform| {
        // SAFETY: UI thread (inside `with_webview`); tokens were obtained from `add_DevToolsProtocolEventReceived`
        // on this same webview. Best-effort cleanup ignores errors if the webview is already closing.
        unsafe {
            let Ok(core) = platform.controller().CoreWebView2() else {
                return;
            };
            for (name, token) in tokens {
                if let Ok(receiver) = core.GetDevToolsProtocolEventReceiver(&HSTRING::from(name)) {
                    let _ = receiver.remove_DevToolsProtocolEventReceived(token);
                }
            }
        }
    });
}

fn register(
    platform: &tauri::webview::PlatformWebview,
    events: &'static [&'static str],
    log: &Arc<EventLog>,
) -> windows_core::Result<Vec<(&'static str, i64)>> {
    let mut tokens = Vec::with_capacity(events.len());
    // SAFETY: UI thread (inside `with_webview`); the receiver keeps the handler alive until `unsubscribe`.
    unsafe {
        let core = platform.controller().CoreWebView2()?;
        for &name in events {
            let receiver = core.GetDevToolsProtocolEventReceiver(&HSTRING::from(name))?;
            let log = Arc::clone(log);
            let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(
                move |_sender, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut json = PWSTR::null();
                    args.ParameterObjectAsJson(&raw mut json)?;
                    let params = serde_json::from_str(&take_pwstr(json)).unwrap_or(Value::Null);
                    let mut session = PWSTR::null();
                    let session_id = args
                        .cast::<ICoreWebView2DevToolsProtocolEventReceivedEventArgs2>()
                        .ok()
                        .and_then(|a| a.SessionId(&raw mut session).ok())
                        .map(|()| take_pwstr(session))
                        .filter(|s| !s.is_empty());
                    log.push(CdpEvent {
                        method: name.to_owned(),
                        params,
                        session_id,
                    });
                    Ok(())
                },
            ));
            let mut token = 0_i64;
            receiver.add_DevToolsProtocolEventReceived(&handler, &raw mut token)?;
            tokens.push((name, token));
        }
    }
    Ok(tokens)
}

/// Forces the webview's rasterization scale (DPI) to `scale`, or back to following the monitor with `None`.
/// Only for tests of DPI handling: it makes a 100% screen behave like 125/150/200%.
pub fn force_scale<R: Runtime>(webview: &Webview<R>, scale: Option<f64>) -> Result<f64> {
    on_ui_thread(webview, CALL_TIMEOUT, move |platform, tx| {
        let done = || -> windows_core::Result<f64> {
            // SAFETY: UI thread (inside `with_webview`), valid controller.
            unsafe {
                let controller = platform.controller().cast::<ICoreWebView2Controller3>()?;
                controller.SetShouldDetectMonitorScaleChanges(scale.is_none())?;
                if let Some(scale) = scale {
                    controller.SetRasterizationScale(scale)?;
                }
                let mut now = 0.0;
                controller.RasterizationScale(&raw mut now)?;
                Ok(now)
            }
        };
        let _ = tx.send(done().map_err(cdp));
    })
}
