# feature: browser

In-app browser the agent drives.

Public surface: `index.ts`. Talks to the system only through `api/browserApi.ts`.

## Native view and airspace

The page is a native webview that Rust (`archa-tauri-browser::BrowserPanel`) places over the dashed slot of
`BrowserPanel`; `useBrowserSlot` reports the slot rectangle (ResizeObserver, window resize, scroll) through
`platform.browser.setBounds`, `null` hides the view. A native view always paints above HTML, so anything that must
overlap it (the Menu button shows the pattern) first takes `platform.browser.snapshot()`, shows that still in the slot
and hides the view. Evidence: `docs/blueprint/cdp-spike.md`.
