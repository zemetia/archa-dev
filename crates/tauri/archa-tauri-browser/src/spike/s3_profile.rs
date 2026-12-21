//! Risk 3: the browser has its own persistent profile, apart from the UI webview, and a login survives a restart.

use archa_tools::BrowserControl;
use serde_json::Value;
use tauri::Runtime;

use super::ctx::Ctx;
use super::report::Recorder;

/// Cookies the server saw, as `name=value; ...` (what `/cookie/get` echoes from the request header).
fn server_cookies<R: Runtime>(ctx: &Ctx<R>) -> Result<String, String> {
    let b = ctx.goto(&ctx.fx.url("/cookie/get"))?;
    let body = b
        .eval("document.body.innerText")
        .map_err(|e| e.to_string())?;
    let json: Value =
        serde_json::from_str(body.as_str().unwrap_or("{}")).map_err(|e| e.to_string())?;
    Ok(json["cookie"].as_str().unwrap_or_default().to_owned())
}

fn profile_note<R: Runtime>(ctx: &Ctx<R>, rec: &mut Recorder) {
    let dir = &ctx.panel.profile().data_dir;
    let entries: Vec<String> = std::fs::read_dir(dir)
        .map(|it| {
            it.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    rec.check(
        dir.join("EBWebView").is_dir(),
        format!(
            "profile dir {} holds a WebView2 user-data folder (EBWebView); entries: {entries:?}",
            dir.display()
        ),
    );
}

pub fn in_process<R: Runtime>(ctx: &Ctx<R>, rec: &mut Recorder) -> Result<(), String> {
    profile_note(ctx, rec);
    let b = ctx.goto(&ctx.fx.url("/cookie/set"))?;
    let cookies = server_cookies(ctx)?;
    rec.check(
        cookies.contains("login=ok") && cookies.contains("session=s1"),
        format!("browser webview keeps the cookies the server set: `{cookies}`"),
    );

    let host = ctx
        .ui
        .eval("location.hostname + ' | ' + document.cookie")
        .map_err(|e| e.to_string())?;
    let ui_cookie = host.as_str().unwrap_or_default();
    rec.check(!ui_cookie.contains("login=ok"), format!("the UI webview (same host name) does NOT see them, so the profiles are separate: `{ui_cookie}`"));

    // An online site, as the task suggests; informative only (needs internet)
    match b
        .navigate("https://httpbin.org/cookies/set?spike=1")
        .and_then(|()| b.eval("document.body.innerText"))
    {
        Ok(v) => rec.note(format!("httpbin.org/cookies/set?spike=1 -> {v}")),
        Err(e) => rec.note(format!(
            "httpbin.org not reachable from here (offline?): {e}"
        )),
    }
    Ok(())
}

/// First process of the restart test.
pub fn set<R: Runtime>(ctx: &Ctx<R>, rec: &mut Recorder) -> Result<(), String> {
    profile_note(ctx, rec);
    ctx.goto(&ctx.fx.url("/cookie/set"))?;
    let cookies = server_cookies(ctx)?;
    rec.check(cookies.contains("login=ok"), format!("cookies set before exit: `{cookies}` (login has Max-Age=86400, session is a session cookie)"));
    rec.note("now the app exits; run again with ARCHA_CDP_SPIKE=persist-check");
    Ok(())
}

/// Second process, after a restart.
pub fn check<R: Runtime>(ctx: &Ctx<R>, rec: &mut Recorder) -> Result<(), String> {
    profile_note(ctx, rec);
    let cookies = server_cookies(ctx)?;
    rec.check(
        cookies.contains("login=ok"),
        format!("persistent login cookie survived the app restart: `{cookies}`"),
    );
    rec.note(format!(
        "session cookie after restart: {} (a session cookie normally does not survive; sites that log in without Max-Age/Expires will ask again, as in Chrome)",
        if cookies.contains("session=s1") { "still there" } else { "gone" }
    ));
    Ok(())
}
