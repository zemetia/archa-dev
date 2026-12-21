# ArchaDev (Tauri / Rust): instructions for Gemini / Antigravity agents

Same project rules as `CLAUDE.md` and `AGENTS.md`; keep the three files consistent when you change one.

## Project

Local-first, agent-first design tool. This repo is **ArchaDev v2** (version starts at `2.0.0`; the Electron app is v1.x), the **Tauri 2 + Rust migration** of the Electron app in
`zemetia/archa-dev` (orphan branch `feat/tauri-migration`). Scaffold stage: crates are stubs written without a build (run the first build before trusting them), nothing is ported yet.
Start with [docs/blueprint/03-migration-phases.md](docs/blueprint/03-migration-phases.md).

## There is NO `src-tauri`

**The shell is `apps/desktop/`** (Rust + `tauri.conf.json`). **The UI is `apps/desktop/ui/`** (React). The shell wraps the UI.
This is deliberate (owner's choice). Never create `src-tauri/`; run `cargo tauri ...` from `apps/desktop`.

## Structure

```
apps/desktop/        Tauri shell, thin (commands/, events.rs, windows.rs, setup.rs, updater.rs)
apps/desktop/ui/     React + Vite + TS (app/, features/<name>/{components,hooks,api,state}, windows/)
apps/cli/            `archa` binary (clap) over archa-api
apps/mcp/            archa-mcp: MCP server library (front end like cli, over archa-api only)
crates/common/       archa-core, -models, -database, -storage, -export, -imaging, -ai, -tools, -api  (NO tauri)
crates/tauri/        archa-tauri-browser (the only crate besides apps/desktop that may use tauri)
packages/            ui-kit, platform (adapter), bindings (generated), config
docs/                knowledge/, blueprint/, adr/
scripts/             check-boundaries.mjs, gen-bindings.mjs
```

## Rules you must not break

1. Only `apps/desktop` and `crates/tauri/*` depend on `tauri`.
2. Desktop, CLI and MCP call `archa-api` only, never a domain crate.
3. `apps/desktop/src/commands/*`: 3-5 lines, no logic.
4. UI code reaches the system only through `getPlatform()` from `@archa/platform` (keep UI behind the platform adapter).
5. Types shared with Rust come from `packages/bindings`; do not edit `generated/`.
6. Every ported module needs parity tests against Electron fixtures.
7. Each crate has `Cargo.toml`, `README.md`, `src/lib.rs` (exports only), `src/error.rs` (one error type), `tests/`.
8. Not-implemented code returns a `NotImplemented` error; no `todo!()`. No `unsafe` anywhere except `crates/tauri/archa-tauri-browser/src/native.rs` (ADR-0006), where every block has a `// SAFETY:` comment.
9. A feature imports another feature only via its `index.ts`; only `features/*/api/**` import `@archa/platform` (Biome + `check-boundaries.mjs`).
10. Crates stay **flat**; when a module passes ~300 lines, split it into a subdomain folder (`foo/mod.rs` + parts).
11. One database for every front end: `Api::open_default()` (`ARCHA_DATA_DIR` / `--data-dir` override); `Api::in_memory()` only in tests.
12. Exports are written by Rust (`export_to_file`, caller-chosen `JobId`, cancel, `export:progress` carries `job_id`); no big byte arrays over IPC.
13. The AI agent reaches the in-app browser only through the `BrowserControl` trait (`archa-tools`); the shell injects `archa-tauri-browser`.
14. Least privilege: new commands go into `apps/desktop/build.rs` `COMMANDS` and the right `capabilities/*.json`; no `core:default`.

## Commands (verify with these, do not invent others)

```bash
pnpm install
cd apps/desktop && cargo tauri dev
cargo build --workspace && cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
node scripts/check-boundaries.mjs        # Rust DAG + TS import rules (--ts-only / --rust-only)
pnpm typecheck && pnpm lint && pnpm test
pnpm --filter @archa/desktop-ui build
pnpm bindings
```

Windows notes: Rust lives in `%USERPROFILE%\.cargo\bin`; the drive may be small, so set `CARGO_TARGET_DIR` to a folder
outside the repo through an environment variable only (never commit a path). Use PowerShell syntax unless in Git Bash.

## Working agreement

- Do only what the task asks. Do not refactor unrelated files, add features nobody requested, or add dependencies without saying why.
- Never claim "tests pass" without running them; paste the command and the result. If you could not run something, say so.
- Do not edit generated files, `deny.toml` or the boundary script to make a check pass; fix the code.
- Conventions: Rust edition 2024, rustfmt, clippy pedantic `-D warnings`, `thiserror` errors. TypeScript strict, Biome (single quotes, semicolons), no `any`, Tailwind tokens from `@archa/config`.
- Docs live in `docs/` (knowledge = what/why, blueprint = how, adr = decisions). Change a rule only through an ADR.

## License

Proprietary, all rights reserved (`LICENSE`). Never add an open-source license.

## Versioning

ArchaDev v2 starts at **2.0.0**. Single source of truth: `[workspace.package] version` in the root `Cargo.toml`
(`tauri.conf.json` has no `version`, so Tauri uses the shell crate's). The `package.json` files mirror it; bump them together.
