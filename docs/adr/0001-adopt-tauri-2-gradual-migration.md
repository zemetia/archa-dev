# ADR-0001: Adopt Tauri 2 with a gradual migration

- Status: accepted
- Date: 2026-12-19
- Deciders: owner (Zemetia)

## Context

ArchaDev ships as an Electron app (Electron 45, ~1 bundled Chromium, Node main process, a utility process for the
core). Costs we want to cut: installer size, memory, and the amount of heavy logic (PDF export, imaging, AI calls)
that runs in JavaScript or depends on Chromium internals. The React UI is the product's identity and is large.

A big-bang rewrite would freeze features for months and risk the in-app browser, which depends on CDP.

## Decision

Move to **Tauri 2 + Rust**, **gradually**, with Electron staying the primary product until parity:

1. One platform-adapter layer in the frontend; Electron adapter now, Tauri adapter later. UI unchanged.
2. Move logic module by module into Rust crates, callable from Electron via napi-rs during the transition and from
   Tauri commands later. Order: PDF export, imaging, AI providers, file/document IO, updater.
3. Build the Tauri shell side by side as a beta ("ArchaDev Beta", own app id and data dir).
4. Cutover: the last Electron release installs the Tauri build and migrates documents and settings. In-app browser
   logins need one re-login (Electron partition vs WebView2 profile differ).
5. AI browser control (mouse, screenshots, page source over CDP on WebView2) is the riskiest piece: run a small spike
   early, finish the port last.

Details: [03-migration-phases.md](../blueprint/03-migration-phases.md), [04-porting-order.md](../blueprint/04-porting-order.md).

## Consequences

Positive

- Smaller installs and lower memory; heavy modules become testable Rust crates reused by app, CLI and MCP.
- Users keep a working product during the whole migration.

Negative / accepted

- Two runtimes to maintain for a while (phase 1 to 5).
- WebView2 is the only engine we can rely on; macOS (WKWebView) has no CDP, so agent browser control is Windows-first.
- Tauri 2 multi-webview is marked unstable; the browser pane may need a fallback design.
- Rust PDF fidelity must be earned (parity suite) instead of inherited from Chromium.

## Alternatives considered

- **Stay on Electron**: no migration risk, but none of the savings.
- **Big-bang rewrite in Tauri**: fastest to a clean codebase, highest risk, long feature freeze.
- **Rewrite UI natively (egui/Iced/Slint)**: loses the React UI and web rendering parity; rejected in [ADR-0003](0003-keep-react-ui.md).
