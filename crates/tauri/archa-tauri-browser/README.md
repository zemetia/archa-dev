# archa-tauri-browser

In-app browser for Tauri: a webview with a persistent profile plus a CDP client (input, screenshot, DOM).

## Depends on

`tauri`. Deliberately independent of every `archa-*` crate so it can be spiked and tested alone.

May depend on `tauri` (one of the two places allowed to).

## Usage

```rust
use archa_tauri_browser::cdp::{input, screenshot};

let click = input::mouse_click(100.0, 200.0);
assert_eq!(click.len(), 2);
assert_eq!(screenshot::capture(false).method, "Page.captureScreenshot");
```

## Layout

`src/lib.rs` holds public exports only. `src/error.rs` holds this crate's one error type. Logic lives in the
sub-modules; integration tests live in `tests/`.
