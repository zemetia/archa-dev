//! The only module with `unsafe`: the WebView2 COM calls behind `CallDevToolsProtocolMethod`.
//!
//! Threading rule of WebView2: every COM object lives on the UI thread. So nothing here keeps a COM pointer; each call
//! is a closure handed to `Webview::with_webview`, which runs it on the UI thread, and the answer comes back over a
//! channel to the (non-UI) thread that asked. Callers therefore must never run on the UI thread themselves.
#![allow(unsafe_code)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use serde_json::Value;
use tauri::{Runtime, Webview};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_STATE,
    COREWEBVIEW2_PERMISSION_STATE_DENY, ICoreWebView2_11, ICoreWebView2Controller3,
    ICoreWebView2DevToolsProtocolEventReceivedEventArgs2,
    ICoreWebView2PermissionRequestedEventArgs2, ICoreWebView2Settings3, ICoreWebView2Settings5,
    ICoreWebView2Settings6,
};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
    DocumentTitleChangedEventHandler, HistoryChangedEventHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler, take_pwstr,
};
use windows_core::{HSTRING, Interface, PWSTR};

use crate::url::normalize_navigation_url;
use crate::{BrowserError, CdpEvent, EventLog, NativeTabEvent, Result, ZoomOptions, ZoomSettings};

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

/// Turns WebView2's page zoom controls off (so the UI chrome never scales) and pinch zoom on (so a touchpad pinch
/// reaches the page as a ctrl+wheel for the canvas), see the comment below.
pub fn disable_browser_zoom<R: Runtime>(webview: &Webview<R>) -> Result<()> {
    webview
        .with_webview(|platform| {
            // SAFETY: UI thread (inside `with_webview`); controller and core pointers are valid
            // for the duration of this closure.
            unsafe {
                let Ok(core) = platform.controller().CoreWebView2() else {
                    return;
                };
                let Ok(settings) = core.Settings() else {
                    return;
                };
                let _ = settings.SetIsZoomControlEnabled(false);
                // wry ties pinch zoom to `zoomHotkeysEnabled` (false in tauri.conf.json), which leaves it off. Off can
                // make Chromium drop a precision-touchpad pinch before it becomes a ctrl+wheel for the page, so it is
                // turned back on, like Electron v1. The page cancels that wheel itself, so the UI never zooms.
                // `ARCHA_PINCH_ZOOM=0` keeps it off (A/B testing).
                if let Ok(settings5) = settings.cast::<ICoreWebView2Settings5>() {
                    let on = std::env::var("ARCHA_PINCH_ZOOM").map_or(true, |v| v != "0");
                    let _ = settings5.SetIsPinchZoomEnabled(on);
                }
            }
        })
        .map_err(cdp)
}

/// Changes zoom-related WebView2 settings while the app runs (gesture diagnostics A/B switch).
pub fn apply_zoom_options<R: Runtime>(webview: &Webview<R>, options: ZoomOptions) -> Result<()> {
    on_ui_thread(webview, CALL_TIMEOUT, move |platform, tx| {
        // SAFETY: UI thread (inside `with_webview`); controller and core pointers are valid for this closure.
        unsafe {
            if let Ok(core) = platform.controller().CoreWebView2()
                && let Ok(settings) = core.Settings()
            {
                if let Some(on) = options.zoom_control {
                    let _ = settings.SetIsZoomControlEnabled(on);
                }
                if let Some(on) = options.pinch_zoom
                    && let Ok(s5) = settings.cast::<ICoreWebView2Settings5>()
                {
                    let _ = s5.SetIsPinchZoomEnabled(on);
                }
            }
        }
        let _ = tx.send(Ok(()));
    })
}

/// Lists HID devices Raw Input reports that can be touchpads: `(precision, other)` as `vid:pid [page/usage]`.
fn touchpad_devices() -> (Vec<String>, Vec<String>) {
    use windows::Win32::UI::Input::{
        GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RID_DEVICE_INFO,
        RIDI_DEVICEINFO, RIM_TYPEHID,
    };
    let (mut precision, mut other) = (Vec::new(), Vec::new());
    let size = u32::try_from(std::mem::size_of::<RAWINPUTDEVICELIST>()).unwrap_or(0);
    let mut count = 0_u32;
    // SAFETY: Raw Input query calls; every out-pointer refers to a live local, buffers are sized by the first call.
    unsafe {
        if GetRawInputDeviceList(None, &raw mut count, size) != 0 || count == 0 {
            return (precision, other);
        }
        let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize];
        let got = GetRawInputDeviceList(Some(list.as_mut_ptr()), &raw mut count, size);
        if got == u32::MAX {
            return (precision, other);
        }
        for dev in list
            .iter()
            .take(got as usize)
            .filter(|d| d.dwType == RIM_TYPEHID)
        {
            let mut info = RID_DEVICE_INFO {
                cbSize: u32::try_from(std::mem::size_of::<RID_DEVICE_INFO>()).unwrap_or(0),
                ..Default::default()
            };
            let mut len = info.cbSize;
            if GetRawInputDeviceInfoW(
                Some(dev.hDevice),
                RIDI_DEVICEINFO,
                Some((&raw mut info).cast()),
                &raw mut len,
            ) == u32::MAX
            {
                continue;
            }
            let hid = info.Anonymous.hid;
            let id = format!("{:04x}:{:04x}", hid.dwVendorId, hid.dwProductId);
            match (hid.usUsagePage, hid.usUsage) {
                (0x0D, 0x05) => precision.push(id),
                (0x01, 0x02) | (0x0D, 0x04) | (0xFF00..=0xFFFF, _) => {
                    other.push(format!("{id} {:#x}/{:#x}", hid.usUsagePage, hid.usUsage));
                }
                _ => {}
            }
        }
    }
    (precision, other)
}

/// Reads back the zoom-related settings WebView2 actually applies (diagnostics panel).
pub fn zoom_settings<R: Runtime>(webview: &Webview<R>) -> Result<ZoomSettings> {
    on_ui_thread(webview, CALL_TIMEOUT, |platform, tx| {
        // SAFETY: UI thread (inside `with_webview`); controller and core pointers are valid for this closure, and
        // every out-pointer outlives its call.
        let out = unsafe {
            let mut z = ZoomSettings {
                additional_browser_arguments: std::env::var(
                    "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
                )
                .ok(),
                ..ZoomSettings::default()
            };
            let mut factor = 0.0_f64;
            if platform.controller().ZoomFactor(&raw mut factor).is_ok() {
                z.zoom_factor = Some(factor);
            }
            if let Ok(core) = platform.controller().CoreWebView2()
                && let Ok(settings) = core.Settings()
            {
                z.is_zoom_control_enabled = read_bool(|b| settings.IsZoomControlEnabled(b));
                if let Ok(s3) = settings.cast::<ICoreWebView2Settings3>() {
                    z.are_browser_accelerator_keys_enabled =
                        read_bool(|b| s3.AreBrowserAcceleratorKeysEnabled(b));
                }
                if let Ok(s5) = settings.cast::<ICoreWebView2Settings5>() {
                    z.is_pinch_zoom_enabled = read_bool(|b| s5.IsPinchZoomEnabled(b));
                }
                if let Ok(s6) = settings.cast::<ICoreWebView2Settings6>() {
                    z.is_swipe_navigation_enabled = read_bool(|b| s6.IsSwipeNavigationEnabled(b));
                }
            }
            (z.precision_touchpads, z.other_pointing_devices) = touchpad_devices();
            z
        };
        let _ = tx.send(Ok(out));
    })
}

/// Runs a WebView2 getter that fills a `BOOL` out-parameter.
fn read_bool(
    get: impl FnOnce(*mut windows_core::BOOL) -> windows_core::Result<()>,
) -> Option<bool> {
    let mut b = windows_core::BOOL(0);
    get(&raw mut b).ok().map(|()| b.as_bool())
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

/// Registration tokens for WebView2 tab-level COM event handlers, removed cleanly on drop.
#[derive(Clone, Copy, Debug, Default)]
pub struct WebviewEventTokens {
    pub permission_requested: Option<i64>,
    pub new_window_requested: Option<i64>,
    pub navigation_starting: Option<i64>,
    pub navigation_completed: Option<i64>,
    pub history_changed: Option<i64>,
    pub document_title_changed: Option<i64>,
}

/// Returns `true` if `url` is allowed to navigate inside the browser webview:
/// `about:blank` (initial blank tab) or an explicit `http://` / `https://` URL passing
/// [`normalize_navigation_url`]. Cancels `file:`, `javascript:`, `data:`, `chrome:`, `edge:`,
/// `vbscript:`, `tauri:`, `tauri.localhost`, cloud metadata IPs, and other custom schemes.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_allowed_navigation_target(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed == "about:blank" {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return false;
    }
    normalize_navigation_url(trimmed).is_ok()
}

/// Permission policy matching Electron `setPermissionRequestHandler` (`browser.ts:59`).
/// Electron allows only `clipboard-sanitized-write` and `fullscreen`.
/// WebView2 has no separate `clipboard-sanitized-write` or `fullscreen` enum variant, so
/// `CLIPBOARD_READ` and every other permission kind (camera, mic, geolocation, notifications, etc.)
/// are explicitly DENIED.
#[cfg_attr(not(windows), allow(dead_code))]
fn permission_decision(kind: COREWEBVIEW2_PERMISSION_KIND) -> COREWEBVIEW2_PERMISSION_STATE {
    let _ = kind;
    COREWEBVIEW2_PERMISSION_STATE_DENY
}

/// Attaches `PermissionRequested`, `NewWindowRequested`, `NavigationStarting`, `NavigationCompleted`,
/// `HistoryChanged`, and `DocumentTitleChanged` handlers to a child WebView2.
///
/// Every callback is wrapped in `catch_unwind` so no Rust panic can ever cross the COM boundary.
/// Call [`detach_tab_handlers`] when closing or dropping the tab to remove all handlers cleanly.
pub fn attach_tab_handlers<R: Runtime>(
    webview: &Webview<R>,
    on_event: Arc<dyn Fn(NativeTabEvent) + Send + Sync>,
) -> Result<WebviewEventTokens> {
    on_ui_thread(webview, CALL_TIMEOUT, move |platform, tx| {
        let res = register_tab_handlers(&platform, &on_event).map_err(cdp);
        let _ = tx.send(res);
    })
}

/// Removes previously attached WebView2 tab-level COM event handlers.
/// Best-effort: call before `webview.close()` so listeners detach cleanly while `CoreWebView2` is still alive.
pub fn detach_tab_handlers<R: Runtime>(webview: &Webview<R>, tokens: WebviewEventTokens) {
    let _ = webview.with_webview(move |platform| {
        // SAFETY: UI thread (inside `with_webview`); tokens came from `attach_tab_handlers` on this webview.
        // Errors are ignored if the webview is already tearing down.
        unsafe {
            let Ok(core) = platform.controller().CoreWebView2() else {
                return;
            };
            remove_tokens(&core, tokens);
        }
    });
}

/// Removes any registered tokens from `core` (used for both rollback on partial registration failure and drop).
/// Must only be called on the UI thread while `core` is valid.
fn remove_tokens(
    core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    tokens: WebviewEventTokens,
) {
    // SAFETY: caller ensures UI thread and valid `core`.
    unsafe {
        if let Some(t) = tokens.permission_requested {
            let _ = core.remove_PermissionRequested(t);
        }
        if let Some(t) = tokens.new_window_requested {
            let _ = core.remove_NewWindowRequested(t);
        }
        if let Some(t) = tokens.navigation_starting {
            let _ = core.remove_NavigationStarting(t);
        }
        if let Some(t) = tokens.navigation_completed {
            let _ = core.remove_NavigationCompleted(t);
        }
        if let Some(t) = tokens.history_changed {
            let _ = core.remove_HistoryChanged(t);
        }
        if let Some(t) = tokens.document_title_changed {
            let _ = core.remove_DocumentTitleChanged(t);
        }
    }
}

#[allow(clippy::too_many_lines)]
fn register_tab_handlers(
    platform: &tauri::webview::PlatformWebview,
    on_event: &Arc<dyn Fn(NativeTabEvent) + Send + Sync>,
) -> windows_core::Result<WebviewEventTokens> {
    let mut tokens = WebviewEventTokens::default();
    // SAFETY: UI thread (inside `with_webview`); COM keeps handlers alive until `detach_tab_handlers`.
    unsafe {
        let core = platform.controller().CoreWebView2()?;

        // 1. PermissionRequested: deny all except clipboard (Electron parity).
        let perm_handler = PermissionRequestedEventHandler::create(Box::new(|_sender, args| {
            let _ = catch_unwind(AssertUnwindSafe(|| {
                let Some(args) = args else { return };
                let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                if args.PermissionKind(&raw mut kind).is_ok() {
                    let _ = args.SetState(permission_decision(kind));
                } else {
                    let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                }
                if let Ok(args2) = args.cast::<ICoreWebView2PermissionRequestedEventArgs2>() {
                    let _ = args2.SetHandled(true);
                }
            }));
            Ok(())
        }));
        let mut perm_token = 0_i64;
        if let Err(e) = core.add_PermissionRequested(&perm_handler, &raw mut perm_token) {
            remove_tokens(&core, tokens);
            return Err(e);
        }
        tokens.permission_requested = Some(perm_token);

        // 2. NewWindowRequested: always deny native popup and open safe URLs as a new tab.
        let cb_new = Arc::clone(on_event);
        let new_win_handler =
            NewWindowRequestedEventHandler::create(Box::new(move |_sender, args| {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    let Some(args) = args else { return };
                    let _ = args.SetHandled(true);
                    let mut uri = PWSTR::null();
                    if args.Uri(&raw mut uri).is_ok() {
                        let raw = take_pwstr(uri);
                        if raw == "about:blank" || normalize_navigation_url(&raw).is_ok() {
                            let url = if raw == "about:blank" {
                                raw
                            } else {
                                normalize_navigation_url(&raw).unwrap_or(raw)
                            };
                            cb_new(NativeTabEvent::NewWindowRequested { url });
                        }
                    }
                }));
                Ok(())
            }));
        let mut new_win_token = 0_i64;
        if let Err(e) = core.add_NewWindowRequested(&new_win_handler, &raw mut new_win_token) {
            remove_tokens(&core, tokens);
            return Err(e);
        }
        tokens.new_window_requested = Some(new_win_token);

        // 3. NavigationStarting: enforce scheme/host allowlist, mark tab loading, and clear snapshot refs.
        let cb_start = Arc::clone(on_event);
        let nav_start_handler =
            NavigationStartingEventHandler::create(Box::new(move |_sender, args| {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    let Some(args) = args else { return };
                    let mut uri = PWSTR::null();
                    let url = if args.Uri(&raw mut uri).is_ok() {
                        take_pwstr(uri)
                    } else {
                        String::new()
                    };
                    if !is_allowed_navigation_target(&url) {
                        let _ = args.SetCancel(true);
                        return;
                    }
                    cb_start(NativeTabEvent::NavigationStarting { url });
                }));
                Ok(())
            }));
        let mut nav_start_token = 0_i64;
        if let Err(e) = core.add_NavigationStarting(&nav_start_handler, &raw mut nav_start_token) {
            remove_tokens(&core, tokens);
            return Err(e);
        }
        tokens.navigation_starting = Some(nav_start_token);

        // 4. NavigationCompleted: update loading=false and current URL.
        let cb_done = Arc::clone(on_event);
        let nav_done_handler =
            NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    let mut is_success = windows_core::BOOL::default();
                    if let Some(args) = args {
                        let _ = args.IsSuccess(&raw mut is_success);
                    }
                    let url = sender
                        .and_then(|s| {
                            let mut uri = PWSTR::null();
                            s.Source(&raw mut uri).ok().map(|()| take_pwstr(uri))
                        })
                        .unwrap_or_default();
                    cb_done(NativeTabEvent::NavigationCompleted {
                        url,
                        is_success: is_success.as_bool(),
                    });
                }));
                Ok(())
            }));
        let mut nav_done_token = 0_i64;
        if let Err(e) = core.add_NavigationCompleted(&nav_done_handler, &raw mut nav_done_token) {
            remove_tokens(&core, tokens);
            return Err(e);
        }
        tokens.navigation_completed = Some(nav_done_token);

        // 5. HistoryChanged: live canGoBack / canGoForward + URL directly from ICoreWebView2.
        let cb_hist = Arc::clone(on_event);
        let hist_handler = HistoryChangedEventHandler::create(Box::new(move |sender, _args| {
            let _ = catch_unwind(AssertUnwindSafe(|| {
                let Some(s) = sender else { return };
                let mut can_back = windows_core::BOOL::default();
                let mut can_fwd = windows_core::BOOL::default();
                let _ = s.CanGoBack(&raw mut can_back);
                let _ = s.CanGoForward(&raw mut can_fwd);
                let mut uri = PWSTR::null();
                let url = if s.Source(&raw mut uri).is_ok() {
                    take_pwstr(uri)
                } else {
                    String::new()
                };
                cb_hist(NativeTabEvent::HistoryChanged {
                    url,
                    can_go_back: can_back.as_bool(),
                    can_go_forward: can_fwd.as_bool(),
                });
            }));
            Ok(())
        }));
        let mut hist_token = 0_i64;
        if let Err(e) = core.add_HistoryChanged(&hist_handler, &raw mut hist_token) {
            remove_tokens(&core, tokens);
            return Err(e);
        }
        tokens.history_changed = Some(hist_token);

        // 6. DocumentTitleChanged: live page title directly from ICoreWebView2.
        let cb_title = Arc::clone(on_event);
        let title_handler =
            DocumentTitleChangedEventHandler::create(Box::new(move |sender, _args| {
                let _ = catch_unwind(AssertUnwindSafe(|| {
                    let Some(s) = sender else { return };
                    let mut title = PWSTR::null();
                    if s.DocumentTitle(&raw mut title).is_ok() {
                        cb_title(NativeTabEvent::TitleChanged {
                            title: take_pwstr(title),
                        });
                    }
                }));
                Ok(())
            }));
        let mut title_token = 0_i64;
        if let Err(e) = core.add_DocumentTitleChanged(&title_handler, &raw mut title_token) {
            remove_tokens(&core, tokens);
            return Err(e);
        }
        tokens.document_title_changed = Some(title_token);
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

#[cfg(test)]
mod tests {
    use super::*;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE,
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION, COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS,
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
        COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES,
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS,
        COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION,
        COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT,
    };

    #[test]
    fn permission_decision_denies_all_kinds_including_clipboard_read() {
        for kind in [
            COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ,
            COREWEBVIEW2_PERMISSION_KIND_CAMERA,
            COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
            COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
            COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
            COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS,
            COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
            COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE,
            COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY,
            COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS,
            COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES,
            COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT,
            COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION,
        ] {
            assert_eq!(
                permission_decision(kind),
                COREWEBVIEW2_PERMISSION_STATE_DENY,
                "permission kind {kind:?} must be denied"
            );
        }
    }

    #[test]
    fn navigation_starting_allows_only_http_https_and_about_blank() {
        assert!(is_allowed_navigation_target("about:blank"));
        assert!(is_allowed_navigation_target("https://example.com/page"));
        assert!(is_allowed_navigation_target("http://example.com:8080/x"));
        assert!(is_allowed_navigation_target("http://localhost:3000/app"));

        for bad in [
            "",
            "example.com",
            "file:///C:/Windows/System32/drivers/etc/hosts",
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "vbscript:msgbox(1)",
            "chrome://settings",
            "edge://flags",
            "about:srcdoc",
            "tauri://localhost",
            "http://tauri.localhost/index.html",
            "http://169.254.169.254/latest/meta-data/",
            "custom-app://open?x=1",
        ] {
            assert!(
                !is_allowed_navigation_target(bad),
                "NavigationStarting must cancel: {bad}"
            );
        }
    }
}
