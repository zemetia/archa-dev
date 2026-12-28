//! What WebView2 reports for the settings that decide how pinch and zoom gestures behave (diagnostics only).

use serde::Serialize;

/// The effective zoom-related WebView2 settings. `None` means the runtime does not expose that setting.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoomSettings {
    pub is_zoom_control_enabled: Option<bool>,
    pub is_pinch_zoom_enabled: Option<bool>,
    pub is_swipe_navigation_enabled: Option<bool>,
    pub are_browser_accelerator_keys_enabled: Option<bool>,
    pub zoom_factor: Option<f64>,
    pub additional_browser_arguments: Option<String>,
    /// Precision-touchpad (HID usage page 0x0D, usage 0x05) devices Windows reports, as `vid:pid`.
    pub precision_touchpads: Vec<String>,
    /// Other pointing devices that look like touchpads to Raw Input, as `vid:pid usagePage/usage`.
    pub other_pointing_devices: Vec<String>,
}

/// Zoom-related settings the diagnostics panel may change at run time (`None` = leave as is).
#[derive(Debug, Clone, Copy, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoomOptions {
    pub zoom_control: Option<bool>,
    pub pinch_zoom: Option<bool>,
}
