# AGENTS.md

Tool-neutral entry point for coding agents. Details and rationale: [CLAUDE.md](CLAUDE.md) (Claude Code) and
[GEMINI.md](GEMINI.md) (Gemini / Antigravity). Keep all three consistent.

- **What:** ArchaDev v2 (starts at `2.0.0`; Electron app is v1.x), local-first agent-first design tool; this repo is the Tauri 2 + Rust migration (`feat/tauri-migration`).
- **No `src-tauri`:** shell = `apps/desktop/`, UI = `apps/desktop/ui/` (deliberate).
- **Layers:** UI (React, features) -> `@archa/platform` adapter -> Tauri shell (thin commands) -> `archa-api` -> `crates/common/*`.
- **Rules:** only `apps/desktop` and `crates/tauri/*` use `tauri`; desktop/CLI/MCP (`apps/*`) go through `archa-api`; UI uses `getPlatform()` only and features import each other via `index.ts` only (enforced); TS types come from `packages/bindings`; every ported module needs parity tests; crates stay flat until ~300 lines; one shared database (`Api::open_default()`); exports are written by Rust with a `JobId`; the agent uses the browser via `BrowserControl`; capabilities are least privilege; `unsafe` is forbidden except in `crates/tauri/archa-tauri-browser/src/native.rs` (each block with a `// SAFETY:` comment, ADR-0006). Details in CLAUDE.md.
- **Verify before saying done:**
  `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --all --check && node scripts/check-boundaries.mjs && pnpm typecheck && pnpm lint && pnpm --filter @archa/desktop-ui build`
- **Run:** `pnpm install`, then `cd apps/desktop && cargo tauri dev`.
- **License:** proprietary, all rights reserved (`LICENSE`); never add an open-source license.
- **Docs:** `docs/knowledge` (what/why), `docs/blueprint` (how), `docs/adr` (decisions). Start at `docs/blueprint/01-architecture.md`; traced flows in `08-flows.md`.
