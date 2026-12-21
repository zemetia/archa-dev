use std::sync::Arc;
use std::time::Duration;

use archa_tauri_browser::cdp::{CdpCommand, CdpTransport, input, page};
use archa_tauri_browser::{BrowserError, CdpBrowser, CdpEvent, EventLog, PanelBounds};
use archa_tools::BrowserControl;
use serde_json::{Value, json};

fn load_event() -> CdpEvent {
    CdpEvent {
        method: page::LOAD_EVENT.to_owned(),
        params: json!({}),
        session_id: None,
    }
}

#[test]
fn an_event_that_arrives_before_the_wait_is_not_missed() {
    let log = EventLog::default();
    let mark = log.mark();
    log.push(load_event());
    assert!(
        log.wait_after(mark, Duration::from_millis(10), |e| e.method
            == page::LOAD_EVENT)
            .is_some()
    );
}

#[test]
fn events_before_the_mark_are_ignored() {
    let log = EventLog::default();
    log.push(load_event());
    let mark = log.mark();
    assert!(
        log.wait_after(mark, Duration::from_millis(30), |e| e.method
            == page::LOAD_EVENT)
            .is_none()
    );
}

#[test]
fn a_waiter_wakes_up_when_the_event_comes_from_another_thread() {
    let log = Arc::new(EventLog::default());
    let mark = log.mark();
    let sender = Arc::clone(&log);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(40));
        sender.push(load_event());
    });
    assert!(
        log.wait_after(mark, Duration::from_secs(5), |e| e.method
            == page::LOAD_EVENT)
            .is_some()
    );
}

/// A transport that records what it was sent and replies like a page of 300x4000 css px.
struct Recording(std::sync::Mutex<Vec<CdpCommand>>);

impl CdpTransport for Recording {
    fn send(&self, command: &CdpCommand) -> Result<Value, BrowserError> {
        self.0.lock().unwrap().push(command.clone());
        Ok(match command.method {
            "Page.getLayoutMetrics" => {
                json!({ "cssContentSize": { "width": 300.0, "height": 20000.0 } })
            }
            "Page.captureScreenshot" => {
                json!({ "data": "aGk=", "clip": command.params.get("clip").cloned() })
            }
            _ => json!({}),
        })
    }
}

#[test]
fn full_page_screenshots_are_clipped_to_the_maximum_height() {
    let browser = CdpBrowser::new(Recording(std::sync::Mutex::default()));
    browser.screenshot(true).unwrap();
    let sent = browser.transport().0.lock().unwrap().clone();
    let methods: Vec<_> = sent.iter().map(|c| c.method).collect();
    assert_eq!(methods, ["Page.getLayoutMetrics", "Page.captureScreenshot"]);
    assert_eq!(sent[1].params["clip"]["height"], 8000.0);
    assert_eq!(sent[1].params["clip"]["width"], 300.0);
}

#[test]
fn navigate_enables_the_page_domain_first() {
    let browser = CdpBrowser::new(Recording(std::sync::Mutex::default()));
    browser.navigate("https://example.com").unwrap();
    let sent = browser.transport().0.lock().unwrap().clone();
    let methods: Vec<_> = sent.iter().map(|c| c.method).collect();
    assert_eq!(methods, ["Page.enable", "Page.navigate"]);
}

#[test]
fn enter_sends_a_carriage_return_and_a_letter_sends_itself() {
    let enter = input::key_press("Enter");
    assert_eq!(enter[0].params["text"], "\r");
    assert_eq!(enter[1].params["type"], "keyUp");
    assert_eq!(input::key_press("a")[0].params["text"], "a");
    assert_eq!(input::key_press("Tab")[0].params["text"], "");
}

#[test]
fn panel_bounds_come_from_the_json_the_ui_sends() {
    let bounds: PanelBounds =
        serde_json::from_value(json!({ "x": 216.8, "y": 112.8, "width": 842.4, "height": 448.0 }))
            .unwrap();
    assert_eq!(bounds.width, 842.4);
}
