//! Risk 5: screenshots while the panel is hidden, off-screen or the window is minimised.

use std::time::{Duration, Instant};

use archa_tools::BrowserControl;
use serde_json::json;
use tauri::{LogicalPosition, Runtime};

use super::ctx::Ctx;
use super::report::Recorder;
use super::util::{png_size, save};
use crate::cdp::{CdpCommand, CdpTransport, emulation};

pub fn run<R: Runtime>(ctx: &Ctx<R>, rec: &mut Recorder) -> Result<(), String> {
    let webview = ctx.open_browser_route()?;
    let b = ctx.goto(&ctx.fx.url("/tall"))?;
    std::thread::sleep(Duration::from_millis(500));
    let s = ctx.ui.eval("(() => { const r = document.querySelector('[data-browser-slot]').getBoundingClientRect(); return [r.x, r.y]; })()").map_err(|e| e.to_string())?;
    let home = LogicalPosition::new(s[0].as_f64().unwrap_or(0.0), s[1].as_f64().unwrap_or(0.0));

    let baseline = b.screenshot(false).map_err(|e| e.to_string())?;
    save(&ctx.out, "s5-baseline.png", &baseline);
    rec.note(format!(
        "baseline (visible): {:?} px, {} bytes",
        png_size(&baseline),
        baseline.len()
    ));
    b.transport().set_timeout(Duration::from_secs(6));

    let mut works = Vec::new();
    let mut shoot = |rec: &mut Recorder, label: &str, key: &str| {
        let started = Instant::now();
        match b.screenshot(false) {
            Ok(png) => {
                save(&ctx.out, &format!("s5-{key}.png"), &png);
                let same = png == baseline;
                rec.note(format!("{label}: screenshot OK in {} ms, {:?} px, identical to the visible one: {same}", started.elapsed().as_millis(), png_size(&png)));
                works.push((key.to_owned(), true));
            }
            Err(e) => {
                rec.note(format!(
                    "{label}: screenshot FAILED after {} ms: {e}",
                    started.elapsed().as_millis()
                ));
                works.push((key.to_owned(), false));
            }
        }
    };

    webview.hide().map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(400));
    shoot(rec, "webview.hide() (IsVisible = false)", "hidden");
    let started = Instant::now();
    let legacy = b
        .transport()
        .send(&crate::cdp::screenshot::capture_from_renderer());
    rec.note(format!(
        "hidden + captureScreenshot(fromSurface: false): {} after {} ms",
        if legacy.is_ok() { "OK" } else { "FAILED" },
        started.elapsed().as_millis()
    ));

    let _ = b.transport().send(&emulation::focus_emulation(true));
    let _ = b.transport().send(&CdpCommand {
        method: "Page.bringToFront",
        params: json!({}),
    });
    shoot(
        rec,
        "hidden + Emulation.setFocusEmulationEnabled + Page.bringToFront",
        "hidden-emulated",
    );

    webview.show().map_err(|e| e.to_string())?;
    webview
        .set_position(LogicalPosition::new(-20000.0, -20000.0))
        .map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(400));
    shoot(
        rec,
        "visible but moved far off-screen (-20000,-20000)",
        "offscreen",
    );
    webview.set_position(home).map_err(|e| e.to_string())?;

    ctx.window.minimize().map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(800));
    shoot(rec, "window minimised", "minimised");
    ctx.window.unminimize().map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(600));

    // the product's own hide (BrowserPanel::hide parks the view off-screen)
    ctx.panel.hide().map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(400));
    shoot(
        rec,
        "BrowserPanel::hide() (parked off-screen, what the UI uses)",
        "panel-hide",
    );
    ctx.panel
        .set_bounds(
            &crate::PanelBounds {
                x: home.x,
                y: home.y,
                width: 400.0,
                height: 300.0,
            },
            "about:blank",
        )
        .map_err(|e| e.to_string())?;

    // route away: React hides the view
    ctx.ui
        .eval("location.hash = '#canvas'; true")
        .map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(700));
    shoot(
        rec,
        "UI left the Browser route (React hid the view)",
        "route-away",
    );
    ctx.ui
        .eval("location.hash = '#browser'; true")
        .map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(900));
    b.transport().set_timeout(crate::webview::DEFAULT_TIMEOUT);

    let ok = |key: &str| works.iter().any(|(k, v)| k == key && *v);
    rec.check(ok("route-away") && ok("panel-hide"), "the product's hide (parked off-screen) keeps screenshots working, also after React hid the view");
    if ok("hidden") && ok("minimised") && ok("route-away") {
        rec.check(true, "screenshots work in every hidden state");
    } else if ok("offscreen") {
        rec.check(
            true,
            "screenshots work while the view is visible but parked off-screen",
        );
        rec.workaround("park the view off-screen instead of hiding it when the agent needs a screenshot while the pane is closed; or reveal first, as Electron does");
    } else {
        rec.check(
            false,
            "no hidden state allowed a screenshot; only a visible view can be captured",
        );
    }
    Ok(())
}
