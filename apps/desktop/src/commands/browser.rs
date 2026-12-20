use archa_api::dto::BrowserStatus;
use archa_tauri_browser::BrowserProfile;

/// Reports the in-app browser state. `available` flips to true when the CDP spike lands (the agent reaches the browser
/// through `archa-api` and `BrowserControl`, not through this command).
#[tauri::command]
pub fn browser_status() -> BrowserStatus {
    BrowserStatus {
        available: false,
        profile: BrowserProfile::DEFAULT_NAME.to_owned(),
    }
}
