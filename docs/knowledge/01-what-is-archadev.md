# What is ArchaDev

ArchaDev is a **local-first design tool** in the spirit of pen.dev and Figma, but **agent-first**: local coding agents
(Claude Code, Antigravity/agy, Codex, Hermes) design inside it through an MCP server and a bundled skill, while the
person watches the canvas change live.

- Owner: Zemetia (GitHub `zemetia`). The current app lives in `zemetia/archa-dev` (Electron, TypeScript, pnpm monorepo).
- This repo (`feat/tauri-migration`, an orphan branch of `zemetia/archa-dev`) is the **Tauri 2 + Rust rewrite foundation**, i.e. **ArchaDev v2**: it starts at version `2.0.0` (the Electron app is v1.x, currently 1.9.0).
  It is a fresh codebase with its own history; nothing is ported yet.
- Why migrate: smaller installer and memory, Rust for the heavy modules (PDF, imaging, AI), no bundled Chromium.
  See [ADR-0001](../adr/0001-adopt-tauri-2-gradual-migration.md).

## What the product does today (Electron, v1.9.0)

| Area           | Summary                                                                                                      |
| -------------- | ------------------------------------------------------------------------------------------------------------ |
| Canvas editor  | Frames, shapes, text, images, connectors, components, variables; undo/redo; Canvas2D renderer                |
| Slides view    | Every top-level frame as a thumbnail at its real ratio                                                       |
| Agent chat     | Per-thread sessions with local agent CLIs, orchestration mode, agent cursors that move like a person         |
| MCP + skills   | `archa mcp` stdio server (`get_state`, `execute`, `inspect`, `screenshot`, `browser`, ...) and design skills |
| Export         | PNG / JPG / SVG / HTML / Tailwind / PDF (Chromium print + image optimiser)                                   |
| Imaging        | Background removal on device (BiRefNet ONNX), image import, chroma-key style effects                         |
| In-app browser | Chromium views the agent drives over CDP; persistent login session                                           |
| Files          | `.archa` documents (zip with sibling asset folder), project folders, `.pen` import                           |
| Shell          | Single instance, `archadev://` protocol, Explorer "Open with Archa", auto-update, notifications              |

Full list with code locations: [02-feature-inventory.md](02-feature-inventory.md).

## Principles carried over

1. Local-first: data stays on the machine; every cache is derivable.
2. One core, three surfaces: app, CLI and MCP all call one API layer (here: `archa-api`).
3. Agents are first-class users: anything a person can do, an agent can do through tools.
4. Minimal-by-default designs; the UI is the owner's identity (violet accent, hexagon mark).

## Where to read next

- Architecture and rules: [blueprint/01-architecture.md](../blueprint/01-architecture.md), [blueprint/02-module-boundaries.md](../blueprint/02-module-boundaries.md)
- Migration plan: [blueprint/03-migration-phases.md](../blueprint/03-migration-phases.md)
- Source of truth for current behaviour: the Electron repo's `docs/blueprint/` and `docs/knowledge/`.
