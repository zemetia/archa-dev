use archa_tauri_browser::BrowserProfile;
use archa_tauri_browser::cdp::{dom, input, screenshot};
use std::path::Path;

#[test]
fn click_is_press_then_release() {
    let cmds = input::mouse_click(10.0, 20.0);
    assert_eq!(cmds[0].params["type"], "mousePressed");
    assert_eq!(cmds[1].params["type"], "mouseReleased");
    assert_eq!(cmds[1].params["x"], 10.0);
}

#[test]
fn builders_target_the_right_methods() {
    assert_eq!(input::insert_text("hi").method, "Input.insertText");
    assert_eq!(
        screenshot::capture(true).params["captureBeyondViewport"],
        true
    );
    assert_eq!(dom::evaluate("1+1").params["returnByValue"], true);
    assert_eq!(
        dom::accessibility_tree().method,
        "Accessibility.getFullAXTree"
    );
}

#[test]
fn profile_lives_under_app_data() {
    let p = BrowserProfile::in_app_data(Path::new("data"), BrowserProfile::DEFAULT_NAME);
    assert!(
        p.data_dir.ends_with("browser/archa-browser")
            || p.data_dir.ends_with("browser\\archa-browser")
    );
}
