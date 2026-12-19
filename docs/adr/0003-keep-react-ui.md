# ADR-0003: Keep the React UI

- Status: accepted
- Date: 2026-12-19
- Deciders: owner (Zemetia)

## Context

The renderer of the Electron app (React 19, Zustand 5, Tailwind v4, Vite) holds most of the product: canvas, panels,
inspector, chat, settings, with an identity the owner cares about. Tauri renders any web frontend.

## Decision

Keep the UI in **React 19 + TypeScript + Vite + Tailwind v4 + Zustand** (same stack and major versions as the Electron
app) and move it into `apps/desktop/ui/src/features/*`. All system access goes through `@archa/platform`, so the same UI
bundle can run in Electron and Tauri during the transition.

## Consequences

- The UI is ported by moving files per feature, not rewriting.
- On Windows both shells use the Chromium engine (Electron's Chromium, WebView2), so rendering is close; macOS/Linux
  webviews differ and need their own testing.
- The UI stays free of Rust and Electron imports; contracts are the adapter interface and generated bindings.

## Alternatives considered

- Native Rust UI (egui, Iced, Slint): would discard the existing UI and CSS/HTML-based rendering model, including the HTML node.
- Another web framework (Svelte, Solid): no benefit that justifies a rewrite.
