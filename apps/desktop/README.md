# apps/desktop

The ArchaDev desktop app: a **Tauri 2 shell** that wraps the React UI in `ui/`.
There is deliberately **no `src-tauri/` folder**: the shell is this directory, the UI sits one layer below it.

```
apps/desktop/
├─ Cargo.toml  tauri.conf.json  build.rs  capabilities/  icons/
├─ src/        # Rust shell. Thin: commands -> archa-api
└─ ui/         # React + Vite + TypeScript (pnpm workspace member)
```

## Rules

- `src/commands/*` is 3-5 lines per command: take arguments, call `archa-api`, map the error.
- No domain logic here. If you are writing a loop or a `match` on document data, it belongs in a crate.
- Depends on `archa-api` and `archa-tauri-browser` only (checked by `scripts/check-boundaries.mjs`).
- Updater is a module of this shell for now (`src/updater.rs`).

## Run

```bash
pnpm install
cargo tauri dev          # from apps/desktop (or: pnpm dev from the repo root)
cargo tauri build        # NSIS installer on Windows
```

The Tauri CLI finds `tauri.conf.json` here; `beforeDevCommand` starts Vite in `ui/`.
