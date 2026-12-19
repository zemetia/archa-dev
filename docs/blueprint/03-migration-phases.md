# Migration phases

Strategy agreed with the owner: **gradual, reversible, Electron stays primary until parity.** Each phase ends with exit
criteria that can be checked, not claimed.

| Phase | Name                     | What happens                                                                                                                                                                   |
| ----- | ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 0     | Foundation               | This repo: workspace, crate stubs, shell, UI skeleton, docs, CI, boundary checks.                                                                                              |
| 1     | Platform adapter         | In the Electron repo, route every system call (files, export, browser, notifications, updater) through one interface; Electron adapter now, Tauri adapter later. UI unchanged. |
| 2     | Port modules to Rust     | Move logic module by module into crates, callable from Electron via napi-rs and from Tauri commands. Order in [04-porting-order.md](04-porting-order.md).                      |
| 3     | Tauri beta, side by side | Tauri shell ships as "ArchaDev Beta" (separate identifier `dev.archa.desktop.beta`) next to Electron.                                                                          |
| 4     | Parity                   | Close the gaps listed by the parity suite; browser control last.                                                                                                               |
| 5     | Cutover                  | Last Electron release installs the Tauri app, migrates data, retires Electron.                                                                                                 |

## Exit criteria

**Phase 0 (this repo)**

- `cargo build/test/clippy -D warnings/fmt --check`, boundary check, UI typecheck/lint/build all pass in CI.
- `cargo tauri dev` opens a window showing `ui/`.
- All docs in `docs/` written; CLAUDE.md, AGENTS.md and GEMINI.md consistent.

**Phase 1: platform adapter (Electron repo)**

- No renderer file imports `window.archa` outside the adapter (grep check in CI).
- The same UI bundle runs against the Electron adapter and a mock adapter in tests.
- Interface in `packages/platform` covers every row of [03-electron-dependency-map.md](../knowledge/03-electron-dependency-map.md) the UI touches.

**Phase 2: modules ported** (per module, repeat)

- Rust crate has unit tests and a **parity suite**: same fixtures through the TS implementation and the Rust one, outputs
  compared within a documented tolerance (see [06-testing-parity.md](06-testing-parity.md)).
- Electron calls the Rust module behind a feature flag; flag on for one release without regressions.
- Old TS implementation deleted only after that release.

**Phase 3: Tauri beta**

- Beta installs and runs next to Electron without sharing mutable state (separate app id, separate data dir).
- Opens, edits and saves a real `.archa` document; exports PDF/SVG/PNG through Rust.
- Auto-update channel works end to end with signed artefacts.

**Phase 4: parity**

- Parity checklist (feature inventory) 100% green or each gap explicitly waived by the owner.
- Agent browser control passes the spike's acceptance tests ([07-cdp-spike.md](07-cdp-spike.md)) on Windows.
- Performance: cold start and memory no worse than Electron on the reference machine.

**Phase 5: cutover**

- Final Electron release shows a migration prompt, installs the Tauri build, and runs `archa-storage::legacy::electron::import`.
- Documents, chats, accounts, skills, MCP servers, libraries and settings are present after migration (checked by a fixture `ARCHA_HOME`).
- **One re-login is expected for the in-app browser**: Electron's `persist:archa-browser` storage and WebView2's user-data
  folder are different stores and are not migrated. Tell people in the release notes and the migration dialog.
- Rollback: Electron installer stays downloadable for two releases; migration copies data, never moves it.

## Rules during migration

- Never port and refactor in one change: first make Rust match TS behaviour, then improve.
- Every ported module needs parity tests before the TS code is removed.
- The UI stays React; ADR-0003.
