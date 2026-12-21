//! Risk 1: CDP through WebView2's native API, from Rust, off the UI thread, without freezes.

use std::time::{Duration, Instant};

use archa_tools::BrowserControl;
use serde_json::json;
use tauri::Runtime;

use super::ctx::Ctx;
use super::report::Recorder;
use super::util::{png_size, save, wait_for};
use crate::cdp::{CdpCommand, CdpTransport, page, screenshot};

pub fn run<R: Runtime>(ctx: &Ctx<R>, rec: &mut Recorder) -> Result<(), String> {
    let b = ctx.goto(&ctx.fx.url("/click"))?;
    let log = b.transport().events().ok_or("transport has no event log")?;
    rec.note(format!("webview label = {}", b.transport().label()));

    // Page.navigate + Page.loadEventFired (navigate() waits for the event; here we measure it)
    let mark = log.mark();
    let started = Instant::now();
    b.navigate(&ctx.fx.url("/click"))
        .map_err(|e| e.to_string())?;
    let loaded = log.since(mark).iter().any(|e| e.method == page::LOAD_EVENT);
    rec.check(
        loaded,
        format!(
            "Page.loadEventFired received after Page.navigate ({} ms)",
            started.elapsed().as_millis()
        ),
    );

    // Runtime.evaluate
    rec.check(
        b.eval("1 + 1").map_err(|e| e.to_string())? == json!(2),
        "Runtime.evaluate(1 + 1) == 2",
    );
    let title = b
        .eval("document.title + '|' + navigator.userAgent")
        .map_err(|e| e.to_string())?;
    rec.note(format!("page says: {title}"));

    // DOM.getDocument + DOM.getOuterHTML
    let html = b.read_source().map_err(|e| e.to_string())?;
    rec.check(
        html.contains("id=\"target\"") || html.contains("id=target"),
        format!("DOM.getOuterHTML returned the page ({} bytes)", html.len()),
    );

    // Page.captureScreenshot (viewport and full page)
    let view = b.screenshot(false).map_err(|e| e.to_string())?;
    save(&ctx.out, "s1-viewport.png", &view);
    rec.check(
        png_size(&view).is_some(),
        format!("viewport screenshot is a PNG, {:?} px", png_size(&view)),
    );
    b.navigate(&ctx.fx.url("/tall"))
        .map_err(|e| e.to_string())?;
    let full = b.screenshot(true).map_err(|e| e.to_string())?;
    save(&ctx.out, "s1-fullpage.png", &full);
    let (vw, vh) = png_size(&view).unwrap_or((0, 0));
    let (fw, fh) = png_size(&full).unwrap_or((0, 0));
    rec.check(fh > vh && fw.abs_diff(vw) < 40, format!("full-page screenshot is taller than the viewport: {fw}x{fh} vs {vw}x{vh} (width differs by the scrollbar)"));

    // Input.dispatchMouseEvent: a trusted click on #target
    b.navigate(&ctx.fx.url("/click"))
        .map_err(|e| e.to_string())?;
    ctx.fx.clear_clicks();
    b.click("#target").map_err(|e| e.to_string())?;
    let clicks = wait_for(Duration::from_secs(5), || {
        Some(ctx.fx.clicks()).filter(|c| !c.is_empty())
    });
    let click = clicks.and_then(|c| c.into_iter().next());
    rec.check(
        click
            .as_ref()
            .is_some_and(|c| c.trusted && c.id == "target"),
        format!("Input.dispatchMouseEvent click reached #target as isTrusted: {click:?}"),
    );

    // Input.insertText + Input.dispatchKeyEvent
    b.navigate(&ctx.fx.url("/form"))
        .map_err(|e| e.to_string())?;
    b.type_text("#name", "hello").map_err(|e| e.to_string())?;
    let out = b
        .eval("document.getElementById('out').textContent")
        .map_err(|e| e.to_string())?;
    rec.check(
        out == json!("hello"),
        format!("Input.insertText typed into #name, page shows {out}"),
    );
    b.press_key("Enter").map_err(|e| e.to_string())?;
    b.press_key("a").map_err(|e| e.to_string())?;
    let out = b
        .eval("document.getElementById('out').textContent")
        .map_err(|e| e.to_string())?;
    rec.check(
        out == json!("helloa"),
        format!("Input.dispatchKeyEvent 'a' appended a real keystroke, page shows {out}"),
    );
    let keys = b.eval("window.__keys").map_err(|e| e.to_string())?;
    rec.check(
        keys.to_string().contains("Enter") && keys.to_string().contains('a'),
        format!("Input.dispatchKeyEvent keys seen by the page: {keys}"),
    );

    // Events other than load: console output
    b.transport()
        .send(&CdpCommand {
            method: "Runtime.enable",
            params: json!({}),
        })
        .map_err(|e| e.to_string())?;
    let mark = log.mark();
    b.eval("console.log('spike-console'); 0")
        .map_err(|e| e.to_string())?;
    let seen = log.wait_after(mark, Duration::from_secs(3), |e| {
        e.method == "Runtime.consoleAPICalled"
    });
    rec.check(seen.is_some(), "Runtime.consoleAPICalled event delivered");

    // A protocol error must surface as an error, not hang
    let bad = b.transport().send(&CdpCommand {
        method: "No.suchMethod",
        params: json!({}),
    });
    rec.check(
        bad.is_err(),
        format!("unknown CDP method is an error, not a hang: {bad:?}"),
    );
    let bad = b.transport().send(&CdpCommand {
        method: "Runtime.evaluate",
        params: json!({}),
    });
    rec.note(format!(
        "protocol error text (missing parameter) as WebView2 reports it: {bad:?}"
    ));
    let _ = screenshot::capture(false);

    // Async safety: hammer CDP from several threads while the UI thread must stay responsive
    let worst = std::sync::atomic::AtomicU64::new(0);
    let done = std::sync::atomic::AtomicBool::new(false);
    let started = Instant::now();
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| (0..40).filter(|_| b.eval("1 + 1").is_ok()).count()))
            .collect();
        scope.spawn(|| {
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                let (tx, rx) = std::sync::mpsc::channel();
                let asked = Instant::now();
                if ctx
                    .app
                    .run_on_main_thread(move || {
                        let _ = tx.send(());
                    })
                    .is_ok()
                    && rx.recv_timeout(Duration::from_secs(5)).is_ok()
                {
                    let ms = u64::try_from(asked.elapsed().as_millis()).unwrap_or(u64::MAX);
                    worst.fetch_max(ms, std::sync::atomic::Ordering::Relaxed);
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let ok: usize = workers.into_iter().map(|w| w.join().unwrap_or(0)).sum();
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        rec.check(
            ok == 160,
            format!(
                "160 concurrent Runtime.evaluate calls from 4 threads all answered ({ok}) in {} ms",
                started.elapsed().as_millis()
            ),
        );
    });
    let worst = worst.load(std::sync::atomic::Ordering::Relaxed);
    rec.check(
        worst < 250,
        format!(
            "UI thread stayed responsive during the calls: worst main-thread round trip {worst} ms"
        ),
    );

    // Calling from the UI thread itself would deadlock; we document it and prove the guard (timeout) instead of hanging.
    b.transport().set_timeout(Duration::from_secs(2));
    let (tx, rx) = std::sync::mpsc::channel();
    let b2 = ctx.browser()?;
    ctx.app
        .run_on_main_thread(move || {
            let t = Instant::now();
            let r = b2.eval("1");
            let _ = tx.send((r.is_err(), t.elapsed()));
        })
        .map_err(|e| e.to_string())?;
    let from_ui = rx.recv_timeout(Duration::from_secs(10)).ok();
    b.transport().set_timeout(crate::webview::DEFAULT_TIMEOUT);
    rec.note(format!("calling from the UI thread itself: {from_ui:?} (error after the timeout, no permanent freeze; callers must not do it)"));
    Ok(())
}
