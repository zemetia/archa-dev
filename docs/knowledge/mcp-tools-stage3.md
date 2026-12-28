# Stage 3 MCP Tool Parity & Additive Tools

This note documents how ArchaDev v2's Rust MCP tool surface (`archa-tools` + `archa-api`) relates to the Electron app's `packages/protocol/src/tools.ts`.

## Preserved Electron tool names

All existing Electron tool names are kept verbatim without renaming:

- `list_documents` (global)
- `open_document` (global)
- `new_document` (global)
- `get_state` (document)
- `save_document` (document)
- `inspect` (document) — compact outline with `type`, `id`, `name`, `width×height`, `at (x, y)` (when not in auto-layout flow or when `absolute`), `sizing` (`size h/v` when non-fixed), auto-layout (`row`/`col`, `gap`, `pad`, `align`, `justify`, `grid` + `lineGap`), `no clip`, fills/strokes/effects counts, text preview, visibility/lock/opacity, and `meta.context` notes. Without `node`, it inspects `ToolContext::selection` when non-empty and falls back to the first page root.

## Additive v2 canvas tools (Stage 3)

The following tools do **not** exist in Electron (Electron mutated via the JS `execute` tool, which will be ported in a later stage). They are **additive** v2 tools that share the single Rust `apply_ops` + `run_layout` + undo/redo stack and never rename or replace any Electron tool:

- `get_node` (document) — full JSON of a single node by id or unique name.
- `build` (document) — insert a whole tree in ONE call: `{ nodes: [{type,name,…,children:[…]}], parent? }`, depth-first, atomic (one undo step), max 500 nodes; returns `{created, nodes:[[name,id],…]}`. Preferred over repeated `create_node`.
- `create_node` (document) — insert a node under `parent` (default: first page root) at optional `index`.
- Lenient input (`create_node`, `update_node`, `build`): hex colours (`#rrggbb`, `#rgb`, `#rrggbbaa`, `{r,g,b}`) are converted to oklch; bare colour strings in `fills`/`strokes` become solid paints/strokes; `padding` accepts a number, `[y,x]` or `[t,r,b,l]`; `sizing:"hug"` applies to both axes.
- `update_node` (document) — patch mutable properties of an existing node.
- `move_node` (document) — reparent or reorder a node inside a container.
- `delete_node` (document) — delete a node and its descendants.
- `duplicate_node` (document) — duplicate a node and its subtree inside the same parent with optional `(dx, dy)`.
- `undo` (document) — undo the last mutation (from UI or MCP).
- `redo` (document) — redo the last undone mutation.

## Parity note on `inspect`

- `ToolContext::selection` is wired for callers that supply the active selection; when empty (e.g. headless MCP calls without selection state), `inspect` falls back to the first page root, matching Electron.
- `create_node` forces `children: []` for container nodes and strips `children` from non-containers (subtree insertion uses sequential `insert` ops).
