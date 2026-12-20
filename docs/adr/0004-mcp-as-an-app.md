# ADR-0004: `archa-mcp` is a front end and lives in `apps/mcp`

- Status: accepted
- Date: 2026-12-21
- Deciders: owner (Zemetia)

## Context

ADR-0002 put every library crate under `crates/common/`, including `archa-mcp`. But `archa-mcp` is not a domain crate:
it depends on `archa-api` (the layer above all domain crates) and, like `apps/desktop` and `apps/cli`, it only translates
an outside protocol (MCP over stdio) into `archa-api` calls. Keeping it in `crates/common` made the folder tree say
"below `archa-api`" while the dependency graph said "above it" (see `structure-review.md`).

## Decision

- Move the crate to **`apps/mcp`** (crate name stays `archa-mcp`; it is still a library, `archa mcp serve` in `apps/cli`
  hosts it). A standalone `archa-mcp` binary can be added there later without moving anything.
- Rule R3 is unchanged: `archa-mcp` depends on `archa-api` only. `crates/common/*` now contains domain crates plus
  `archa-api`, nothing else.
- `scripts/check-boundaries.mjs` keeps the `ALLOWED` table (path-independent) and now applies the "no tauri, not even
  transitively" check to every workspace crate except `apps/desktop` and `crates/tauri/*`, so `apps/mcp` and `apps/cli`
  stay tauri-free by construction.

## Consequences

- Positive: the folder tree matches the dependency direction; all front ends are under `apps/`.
- Negative: `[workspace] members` lists `apps/mcp` explicitly; docs that listed `mcp` under `crates/common` were updated.
