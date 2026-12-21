//! Risk 6: reading and clicking inside a cross-site (out-of-process) iframe.

use std::time::Duration;

use archa_tools::BrowserControl;
use serde_json::{Value, json};
use tauri::Runtime;

use super::ctx::Ctx;
use super::report::Recorder;
use super::util::wait_for;
use crate::cdp::{CdpCommand, CdpTransport, dom, input, target};

pub fn run<R: Runtime>(ctx: &Ctx<R>, rec: &mut Recorder) -> Result<(), String> {
    ctx.open_browser_route()?;
    let b = ctx.browser()?;
    let t = b.transport();
    let log = t.events().ok_or("no event log")?;

    // Auto-attach first, so the iframe target is reported when the page creates it.
    let mark = log.mark();
    t.send(&target::auto_attach()).map_err(|e| e.to_string())?;
    b.navigate(&ctx.fx.url("/oopif"))
        .map_err(|e| e.to_string())?;
    let attached = log.wait_after(mark, Duration::from_secs(8), |e| {
        e.method == "Target.attachedToTarget" && e.params["targetInfo"]["type"] == "iframe"
    });
    let Some(attached) = attached else {
        let targets = t
            .send(&target::get_targets())
            .map(|v| v.to_string())
            .unwrap_or_default();
        rec.check(
            false,
            format!("no Target.attachedToTarget for the cross-site iframe; targets: {targets}"),
        );
        rec.note("fallback: read the iframe by navigating the top-level page to its URL, or use --remote-debugging-port + chromiumoxide");
        return Ok(());
    };
    let session = attached.params["sessionId"]
        .as_str()
        .ok_or("attach event without sessionId")?
        .to_owned();
    rec.check(true, format!("Target.setAutoAttach(flatten) reported the iframe as its own target: url {}, session {session}", attached.params["targetInfo"]["url"]));

    // DOM read inside the OOPIF
    let secret = t
        .send_to_session(
            &session,
            &dom::evaluate("document.getElementById('secret').textContent"),
        )
        .map_err(|e| e.to_string())?;
    rec.check(
        secret["result"]["value"] == json!("secret-in-iframe"),
        format!(
            "Runtime.evaluate inside the cross-site iframe read: {}",
            secret["result"]["value"]
        ),
    );
    let doc = t
        .send_to_session(&session, &dom::get_document())
        .map_err(|e| e.to_string())?;
    let root = doc["root"]["nodeId"].as_i64().unwrap_or(0);
    let html = t
        .send_to_session(&session, &dom::outer_html(root))
        .map_err(|e| e.to_string())?;
    rec.check(
        html["outerHTML"]
            .as_str()
            .is_some_and(|h| h.contains("secret-in-iframe")),
        "DOM.getOuterHTML inside the iframe (session) works",
    );

    // Parent cannot read it (same-origin policy): proof it is really cross-origin
    let parent = b.eval("(() => { try { return document.getElementById('frame').contentDocument === null ? 'blocked' : 'readable'; } catch (e) { return 'blocked'; } })()").map_err(|e| e.to_string())?;
    rec.check(
        parent == json!("blocked"),
        format!("the parent page cannot read the iframe (cross-origin): {parent}"),
    );

    // Click inside it: parent's iframe rect + the button's rect inside the frame
    let frame_rect = b.eval("(() => { const r = document.getElementById('frame').getBoundingClientRect(); return { x: r.x, y: r.y }; })()").map_err(|e| e.to_string())?;
    let inner = t
        .send_to_session(&session, &dom::evaluate("(() => { const r = document.getElementById('inner').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()"))
        .map_err(|e| e.to_string())?;
    let at = |v: &Value, k: &str| v[k].as_f64().unwrap_or(0.0);
    let (x, y) = (
        at(&frame_rect, "x") + at(&inner["result"]["value"], "x"),
        at(&frame_rect, "y") + at(&inner["result"]["value"], "y"),
    );
    ctx.fx.clear_clicks();
    for c in input::mouse_click(x, y) {
        t.send(&c).map_err(|e| e.to_string())?; // top-level session: Chromium routes it to the frame under the point
    }
    let click = wait_for(Duration::from_secs(5), || {
        ctx.fx.clicks().into_iter().next()
    });
    rec.check(
        click.as_ref().is_some_and(|c| c.page == "frame" && c.id == "inner" && c.trusted),
        format!("a click sent to the top-level page at {x:.0},{y:.0} landed on #inner inside the iframe: {click:?}"),
    );

    // Also clicking through the session itself
    ctx.fx.clear_clicks();
    for c in input::mouse_click(
        at(&inner["result"]["value"], "x"),
        at(&inner["result"]["value"], "y"),
    ) {
        t.send_to_session(&session, &c).map_err(|e| e.to_string())?;
    }
    let click = wait_for(Duration::from_secs(5), || {
        ctx.fx.clicks().into_iter().next()
    });
    rec.note(format!("Input.dispatchMouseEvent through the iframe's own session (frame-local coordinates): {click:?}"));
    let _ = CdpCommand {
        method: "x",
        params: json!({}),
    };
    t.send(&CdpCommand {
        method: "Target.setAutoAttach",
        params: json!({ "autoAttach": false, "waitForDebuggerOnStart": false, "flatten": true }),
    })
    .map_err(|e| e.to_string())?;
    Ok(())
}
