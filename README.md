# ArchaDev (Tauri)

Foundation for **ArchaDev v2** (starts at version `2.0.0`): the migration of ArchaDev, a local-first, agent-first design tool, from Electron (v1.x) to **Tauri 2 + Rust**.
This is a scaffold: the workspace, crate stubs, shell, UI skeleton, docs and CI are in place; features are ported
module by module (see the plan below). The Electron app in [`zemetia/archa-dev`](https://github.com/zemetia/archa-dev) stays primary until parity.

## Layout

```
apps/
  desktop/        Tauri shell (Rust, thin)   <- there is no src-tauri: this IS the shell
    ui/           React + Vite + TS UI        <- the shell wraps the UI
  cli/            `archa` binary (clap)
  mcp/            archa-mcp, MCP server library (front end, over archa-api only)
crates/
  common/         archa-core, models, database, storage, export, imaging, ai, tools, api       (no tauri)
  tauri/          archa-tauri-browser                                                         (may use tauri)
packages/         ui-kit, platform (adapter), bindings (TS from Rust), config
docs/             knowledge/  blueprint/  adr/
scripts/          check-boundaries.mjs, gen-bindings.mjs
```

Layers: `UI -> @archa/platform adapter -> shell commands -> archa-api -> crates/common/*`.
Why the shell wraps the UI and why `src-tauri` is absent: [ADR-0002](docs/adr/0002-folder-layout.md).

## Requirements (Windows)

- Rust stable (see `rust-toolchain.toml`) and Visual Studio Build Tools 2022 with the C++ workload
- WebView2 runtime (ships with Windows 11)
- Node >= 22 and pnpm 9.15 (`corepack enable`)
- Tauri CLI: `cargo install tauri-cli --version "^2" --locked`

Optional, on a small drive: set `CARGO_TARGET_DIR` (environment variable only) to a folder outside the repo.

## Run

```bash
pnpm install
cd apps/desktop
cargo tauri dev        # starts Vite on :1420 and opens the window
cargo tauri build      # NSIS installer
```

## Verify

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
node scripts/check-boundaries.mjs   # only apps/desktop + crates/tauri/* may depend on tauri
pnpm typecheck && pnpm lint && pnpm test
pnpm --filter @archa/desktop-ui build
pnpm bindings                       # regenerate TS types after changing Rust types
```

## Migration plan (short)

1. **Platform adapter**: all system calls go through one interface; Electron adapter now, Tauri later. UI unchanged.
2. **Port modules to Rust** (PDF export, imaging, AI providers, file IO, updater), callable from Electron via napi-rs and from Tauri.
3. **Tauri beta** side by side with Electron.
4. **Cutover**: last Electron release installs Tauri and migrates data. In-app browser logins need one re-login.
5. **AI browser control** (CDP on WebView2) is the riskiest part: early spike, finished last.

Read next: [blueprint/03-migration-phases.md](docs/blueprint/03-migration-phases.md),
[blueprint/02-module-boundaries.md](docs/blueprint/02-module-boundaries.md), [knowledge/](docs/knowledge/).
Agent instructions: [CLAUDE.md](CLAUDE.md), [GEMINI.md](GEMINI.md), [AGENTS.md](AGENTS.md).

## License

Proprietary. Copyright (c) 2026 Zemetia. All rights reserved. The code is visible for reference only; see [LICENSE](LICENSE).
