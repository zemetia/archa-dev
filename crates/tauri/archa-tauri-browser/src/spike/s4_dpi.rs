//! Risk 4: clicks land where intended at 100, 125, 150 and 200 % scaling.
//!
//! The test machine has one real scale; the other scales are forced on the browser webview with WebView2's
//! `RasterizationScale`, which changes `devicePixelRatio`, the CSS viewport and the screenshot size exactly like a
//! real monitor scale does.

use std::time::Duration;

use archa_tools::BrowserControl;
use serde_json::json;
use tauri::{LogicalPosition, LogicalSize, Runtime};

use super::ctx::Ctx;
use super::report::Recorder;
use super::util::{png_size, save, wait_for};

const SCALES: [f64; 4] = [1.0, 1.25, 1.5, 2.0];

pub fn run<R: Runtime>(ctx: &Ctx<R>, rec: &mut Recorder) -> Result<(), String> {
    ctx.open_browser_route()?;
    let b = ctx.browser()?;
    let real = ctx.window.scale_factor().map_err(|e| e.to_string())?;
    rec.note(format!("this machine's real window scale factor: {real}"));

    for scale in SCALES {
        let applied = b
            .transport()
            .force_scale(Some(scale))
            .map_err(|e| e.to_string())?;
        let page = ctx.goto(&ctx.fx.url("/dpi"))?;
        let info = page
            .eval("({ dpr: window.devicePixelRatio, w: window.innerWidth, h: window.innerHeight })")
            .map_err(|e| e.to_string())?;
        let dpr = info["dpr"].as_f64().unwrap_or(0.0);
        let inner_w = info["w"].as_f64().unwrap_or(1.0);
        rec.check((dpr - scale).abs() < 0.01, format!("scale {scale}: WebView2 applied {applied}, page sees devicePixelRatio {dpr}, viewport {inner_w}x{} css px", info["h"]));

        let shot = page.screenshot(false).map_err(|e| e.to_string())?;
        save(
            &ctx.out,
            &format!("s4-dpi-{}.png", (scale * 100.0).round()),
            &shot,
        );
        let (pw, _) = png_size(&shot).unwrap_or((0, 0));
        let ratio = f64::from(pw) / inner_w;
        rec.check((ratio - dpr).abs() < 0.02, format!("scale {scale}: screenshot is {pw} px wide = viewport x {ratio:.3} (device pixels, not css px)"));

        for id in ["s1", "s2", "s3", "s4"] {
            // (a) by selector: CSS px straight from the DOM (the click scrolls the element into view first)
            let (cx, cy) = page
                .center_of(&format!("#{id}"))
                .map_err(|e| e.to_string())?;
            ctx.fx.clear_clicks();
            page.click(&format!("#{id}")).map_err(|e| e.to_string())?;
            let hit = landed(ctx, id, cx, cy);
            rec.check(
                hit.is_ok(),
                format!("scale {scale}: click by selector on #{id} -> {hit:?}"),
            );

            // (b) by screenshot pixels, the way a vision agent sees it: device px / ratio = css px
            page.eval("window.scrollTo(0, 0)")
                .map_err(|e| e.to_string())?;
            let (cx, cy) = {
                let r = page
                    .eval(&format!("(() => {{ const r = document.getElementById('{id}').getBoundingClientRect(); return {{ x: r.x + r.width / 2, y: r.y + r.height / 2 }}; }})()"))
                    .map_err(|e| e.to_string())?;
                (
                    r["x"].as_f64().unwrap_or(0.0),
                    r["y"].as_f64().unwrap_or(0.0),
                )
            };
            let (px, py) = (cx * ratio, cy * ratio); // what the screenshot shows
            ctx.fx.clear_clicks();
            page.click_at(px / ratio, py / ratio)
                .map_err(|e| e.to_string())?;
            let hit = landed(ctx, id, cx, cy);
            rec.check(hit.is_ok(), format!("scale {scale}: click from screenshot pixels ({px:.0},{py:.0}) / {ratio:.2} on #{id} -> {hit:?}"));
        }
    }
    b.transport().force_scale(None).map_err(|e| e.to_string())?;

    // The panel rectangle: logical px from React -> physical px of the native view
    let wv = ctx.panel.webview().ok_or("no browser webview")?;
    wv.set_position(LogicalPosition::new(301.0, 151.0))
        .map_err(|e| e.to_string())?;
    wv.set_size(LogicalSize::new(641.0, 421.0))
        .map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(300));
    let r = wv.bounds().map_err(|e| e.to_string())?;
    let p = r.position.to_physical::<i32>(real);
    let s = r.size.to_physical::<u32>(real);
    let want = |v: f64| (v * real).round();
    rec.check(
        (f64::from(p.x) - want(301.0)).abs() <= 1.0 && (f64::from(s.width) - want(641.0)).abs() <= 1.0,
        format!("panel bounds: logical 301,151 641x421 -> physical {},{} {}x{} at scale {real} (odd sizes survive the conversion)", p.x, p.y, s.width, s.height),
    );
    rec.note("rule: CDP mouse coordinates are CSS px of the page viewport; screenshots are device px; panel bounds are logical px. Divide screenshot pixels by (png width / innerWidth).");
    rec.note("limit: real OS scaling changes (dragging the window between monitors with different scales) were simulated, not performed; ShouldDetectMonitorScaleChanges stays on in production");
    let _ = json!(null);
    Ok(())
}

fn landed<R: Runtime>(ctx: &Ctx<R>, id: &str, cx: f64, cy: f64) -> Result<String, String> {
    let click = wait_for(Duration::from_secs(5), || {
        ctx.fx.clicks().into_iter().next()
    })
    .ok_or("the page never reported a click")?;
    if click.id == id && click.trusted && (click.x - cx).abs() <= 1.0 && (click.y - cy).abs() <= 1.0
    {
        Ok(format!(
            "hit {} at {:.1},{:.1}, trusted, dpr {}",
            click.id, click.x, click.y, click.dpr
        ))
    } else {
        Err(format!(
            "expected {id} at {cx:.1},{cy:.1} but page saw {click:?}"
        ))
    }
}
