//! Risk 2: a second webview inside the main window that follows a React panel, and the "airspace" problem.

use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use tauri::{LogicalSize, Runtime, Webview};

use super::capture::{self, Point, Rgb};
use super::ctx::Ctx;
use super::report::Recorder;
use super::util::{save, wait_for};
use crate::PanelBounds;

const GREEN: Rgb = Rgb(0, 176, 80);
const RED: Rgb = Rgb(255, 0, 0);

fn slot<R: Runtime>(ctx: &Ctx<R>) -> Result<PanelBounds, String> {
    let v = ctx
        .ui
        .eval(
            "(() => { const r = document.querySelector('[data-browser-slot]')?.getBoundingClientRect(); \
             return r ? { x: r.x, y: r.y, width: r.width, height: r.height } : null; })()",
        )
        .map_err(|e| e.to_string())?;
    serde_json::from_value(v).map_err(|e| format!("no browser slot in the UI: {e}"))
}

/// The webview's bounds in physical pixels relative to the window's client area.
fn physical<R: Runtime>(webview: &Webview<R>, scale: f64) -> Result<(i32, i32, u32, u32), String> {
    let r = webview.bounds().map_err(|e| e.to_string())?;
    let p = r.position.to_physical::<i32>(scale);
    let s = r.size.to_physical::<u32>(scale);
    Ok((p.x, p.y, s.width, s.height))
}

fn follows<R: Runtime>(
    ctx: &Ctx<R>,
    webview: &Webview<R>,
    rec: &mut Recorder,
    when: &str,
) -> Result<(), String> {
    let scale = ctx.window.scale_factor().map_err(|e| e.to_string())?;
    let slot = slot(ctx)?;
    let (x, y, w, h) = physical(webview, scale)?;
    let want = |v: f64| (v * scale).round();
    let close = |a: f64, b: f64| (a - b).abs() <= 2.0;
    rec.check(
        close(f64::from(x), want(slot.x)) && close(f64::from(y), want(slot.y)) && close(f64::from(w), want(slot.width)) && close(f64::from(h), want(slot.height)),
        format!("{when}: webview {x},{y} {w}x{h} px follows the React slot {:.1},{:.1} {:.1}x{:.1} css px at scale {scale}", slot.x, slot.y, slot.width, slot.height),
    );
    Ok(())
}

/// Pixel colour on screen at a point given in logical px of the window's client area.
fn screen_color<R: Runtime>(
    ctx: &Ctx<R>,
    save_as: Option<&str>,
    at: &[(f64, f64)],
) -> Result<Vec<Rgb>, String> {
    let scale = ctx.window.scale_factor().map_err(|e| e.to_string())?;
    let origin = ctx.window.inner_position().map_err(|e| e.to_string())?;
    let size = ctx.window.inner_size().map_err(|e| e.to_string())?;
    let points: Vec<Point> = at
        .iter()
        .map(|(x, y)| Point {
            x: (x * scale).round() as i32,
            y: (y * scale).round() as i32,
        })
        .collect();
    let path = save_as.map(|n| ctx.out.join(n));
    capture::screen(
        path.as_deref(),
        origin.x,
        origin.y,
        i32::try_from(size.width).unwrap_or(1),
        i32::try_from(size.height).unwrap_or(1),
        &points,
    )
}

pub fn run<R: Runtime>(ctx: &Ctx<R>, rec: &mut Recorder) -> Result<(), String> {
    let webview = ctx.open_browser_route()?;
    rec.check(true, "React's ResizeObserver -> browser_set_bounds created the second webview in the main window");
    ctx.window
        .set_always_on_top(true)
        .map_err(|e| e.to_string())?;
    ctx.window.set_focus().map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(800));
    follows(ctx, &webview, rec, "initial layout")?;

    // resize the window: the React slot changes, the webview must follow within a moment
    ctx.window
        .set_size(LogicalSize::new(1500.0, 950.0))
        .map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(900));
    follows(ctx, &webview, rec, "after growing the window")?;
    ctx.window
        .set_size(LogicalSize::new(1100.0, 800.0))
        .map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(900));
    follows(ctx, &webview, rec, "after shrinking the window")?;

    // something solid to look at
    ctx.goto(&ctx.fx.url("/color"))?;
    std::thread::sleep(Duration::from_millis(500));
    let s = slot(ctx)?;
    let centre = (s.x + s.width / 2.0, s.y + s.height / 2.0);
    let c = screen_color(ctx, Some("s2-panel-visible.png"), &[centre])?;
    rec.check(
        c[0].near(GREEN),
        format!("screen shows the browser page in the slot: {:?}", c[0]),
    );

    // hide / show with the route
    ctx.ui
        .eval("location.hash = '#canvas'; true")
        .map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(700));
    let c = screen_color(ctx, None, &[centre])?;
    rec.check(
        !c[0].near(GREEN),
        format!(
            "leaving the Browser route hides the native view: {:?}",
            c[0]
        ),
    );
    ctx.ui
        .eval("location.hash = '#browser'; true")
        .map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(900));
    let s = slot(ctx)?;
    let centre = (s.x + s.width / 2.0, s.y + s.height / 2.0);
    let c = screen_color(ctx, None, &[centre])?;
    rec.check(
        c[0].near(GREEN),
        format!("returning shows it again: {:?}", c[0]),
    );

    airspace(ctx, rec, &s)
}

/// A red HTML overlay (z-index max) half over the native view, half over plain UI.
fn airspace<R: Runtime>(ctx: &Ctx<R>, rec: &mut Recorder, s: &PanelBounds) -> Result<(), String> {
    let over = (s.x + 40.0, s.y + 40.0); // fully inside the slot
    let above = (s.x + 40.0, s.y - 25.0); // above the slot, plain UI
    ctx.ui
        .eval(&format!(
            "(() => {{ for (const [id, x, y] of [['spike-over', {}, {}], ['spike-above', {}, {}]]) {{ \
             const d = document.createElement('div'); d.id = id; \
             d.style.cssText = `position:fixed;left:${{x}}px;top:${{y}}px;width:60px;height:20px;background:#ff0000;z-index:2147483647`; \
             document.body.appendChild(d); }} return true; }})()",
            over.0 - 30.0, over.1 - 10.0, above.0 - 30.0, above.1 - 10.0
        ))
        .map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(400));
    let c = screen_color(ctx, Some("s2-airspace-overlay.png"), &[over, above])?;
    rec.check(
        c[1].near(RED),
        format!(
            "control: the HTML overlay is drawn over plain UI: {:?}",
            c[1]
        ),
    );
    let covered = c[0].near(GREEN);
    rec.check(covered, format!("AIRSPACE CONFIRMED: an HTML overlay with z-index max over the native view stays hidden behind it (pixel {:?}, overlay is red)", c[0]));

    // Workaround: still image + hide the native view, then the overlay is visible again
    let b = ctx.browser()?;
    let png = archa_tools::BrowserControl::screenshot(&*b, false).map_err(|e| e.to_string())?;
    save(&ctx.out, "s2-snapshot.png", &png);
    let data = format!("data:image/png;base64,{}", STANDARD.encode(png));
    ctx.ui
        .eval(&format!(
            "(() => {{ const i = document.createElement('img'); i.id = 'spike-still'; i.src = {}; \
             i.style.cssText = 'position:fixed;left:{}px;top:{}px;width:{}px;height:{}px;z-index:1000'; \
             document.body.appendChild(i); return true; }})()",
            serde_json::to_string(&data).unwrap_or_default(), s.x, s.y, s.width, s.height
        ))
        .map_err(|e| e.to_string())?;
    ctx.panel.hide().map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(600));
    let far = (s.x + s.width - 40.0, s.y + s.height - 40.0);
    let c = screen_color(ctx, Some("s2-airspace-workaround.png"), &[over, far])?;
    rec.check(
        c[0].near(RED),
        format!(
            "workaround: with the view swapped for a still, the overlay shows on top: {:?}",
            c[0]
        ),
    );
    rec.check(
        c[1].near(GREEN),
        format!("workaround: the still looks like the live page: {:?}", c[1]),
    );
    rec.workaround("airspace: native view always paints above HTML; while a menu/dialog is open the UI swaps the view for a snapshot (browser_snapshot) and hides it (browser_set_bounds(null)); implemented in BrowserPanel (Menu button)");

    // clean up and restore
    ctx.ui
        .eval("document.getElementById('spike-over')?.remove(); document.getElementById('spike-above')?.remove(); document.getElementById('spike-still')?.remove(); true")
        .map_err(|e| e.to_string())?;
    ctx.panel
        .set_bounds(s, "about:blank")
        .map_err(|e| e.to_string())?;
    let back = wait_for(Duration::from_secs(3), || {
        Some(()).filter(|()| ctx.panel.webview().is_some())
    });
    rec.check(back.is_some(), "view restored after the overlay closed");
    ctx.window
        .set_always_on_top(false)
        .map_err(|e| e.to_string())?;
    Ok(())
}
