# ADR-0002: Folder layout (shell wraps UI; common vs tauri crates)

- Status: accepted
- Date: 2026-12-19
- Deciders: owner (Zemetia)
- Amended by [ADR-0004](0004-mcp-as-an-app.md): `archa-mcp` lives in `apps/mcp`, not `crates/common`.

## Context

Tauri's default layout is `src/` (frontend) next to `src-tauri/` (Rust). We need many reusable Rust crates, a CLI, an
MCP server and shared TypeScript packages, and we must keep Tauri out of the domain code so the same crates can run in
Electron (napi-rs), the CLI and tests.

## Decision

```
apps/desktop/        Tauri shell (Rust). Thin. NO src-tauri folder.
apps/desktop/ui/     React UI, one layer below the shell
apps/cli/            `archa` binary (clap)
apps/mcp/            `archa-mcp` MCP server library (front end; moved here by ADR-0004)
crates/common/*      domain crates, never depend on tauri
crates/tauri/*       the only place besides apps/desktop that may depend on tauri
packages/*           shared TypeScript: ui-kit, platform, bindings, config
```

- **Shell wraps UI.** `tauri.conf.json` lives in `apps/desktop`; `frontendDist: "ui/dist"`, `beforeDevCommand: "pnpm --filter @archa/desktop-ui dev"`.
  The UI location is a config detail: changing it means editing `tauri.conf.json` and `pnpm-workspace.yaml` only.
- **One command layer**: `archa-api`. Desktop, CLI and MCP call it; none call a domain crate directly.
- **Rules are enforced** by `scripts/check-boundaries.mjs` and `deny.toml` (see [02-module-boundaries.md](../blueprint/02-module-boundaries.md)).
- Types cross to TS through generated `packages/bindings` (ts-rs).
- UI is split by feature (`features/<name>/{components,hooks,api,state}`).

## References (patterns borrowed)

- **Yaak** (`mountain-loop/yaak`): `yaak-database` as a generic SQLite foundation (pool, migrations, transactions, traits) separate from domain storage; Tauri kept at the edge.
- **Spacedrive**: many small `crates/*` behind a core API consumed by several front ends.
- **Clash Verge Rev**: Tauri app with the Rust shell separated from a reusable core and a TypeScript UI in a workspace.

We took the layering idea from each, not their code.

## Consequences

- Positive: domain crates compile and test without a windowing stack; the CLI and MCP get features for free.
- Negative: more crates and boilerplate per module (README, error type, tests); the non-standard `apps/desktop` shell
  location means the Tauri CLI is run from `apps/desktop` and some Tauri tutorials do not apply verbatim.
- If Tauri tooling ever insists on `src-tauri`, a one-line symlink or moving the folder is a mechanical change.
