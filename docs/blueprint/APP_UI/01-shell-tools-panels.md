# App UI — 01: Shell, Tools and Panels

← [APP_UI.md](../APP_UI.md) | [Blueprint INDEX](../INDEX.md) | [02 — Components and tokens →](./02-components-tokens.md)

**Phase:** 2 (shell, core tools), 8 (review), 11 (Inspect). Code: `apps/desktop/src/renderer/`.

---

## Renderer Layout

```
src/renderer/
├── main.tsx              root, connect core, providers
├── app/                  Shell.tsx, StartScreen.tsx, routes per workspace
├── canvas/               CanvasView, input/ (pointer, keyboard → ops), overlays/, tools/
├── features/
│   ├── layers/  design-panel/  inspect/  variables/  library/
│   ├── comments/  review/  activity/  issues/  agents/  palette/
│   └── settings/
├── stores/               Zustand view stores → 03-state.md
└── lib/                  core client hook, shortcuts registry, formatters
```

---

## Shell

```
┌ Title bar: project/file · pages · agent status · export · ⋯ ───────────────┐
├ Tool rail ┬ Left panel ┬──────────── Canvas ─────────────┬ Right panel ──────┤
│           │ Layers     │                                 │ Design / Inspect  │
│           │ Assets/Lib │                                 │                   │
│           │ Comments   │                                 │                   │
│           │ Activity   │                                 │                   │
│           │ Issues     │                                 │                   │
├───────────┴────────────┴─────────────────────────────────┴───────────────────┤
│ Agent dock: runs, timeline, steer box, decisions (collapsible)               │
└──────────────────────────────────────────────────────────────────────────────┘
```

---

## Tool Rail

Built today (`ui/ToolRail.tsx`, keys in `TOOL_KEYS`): a family button shows its last tool; the chevron under it opens the family (check = active). On a short window the rail scrolls (thin scrollbar) instead of running off the canvas; family menus are fixed beside their button and close when the rail scrolls.

| Rail item | Key | Family / behaviour | Code |
|---|---|---|---|
| Pointer | V · K · H (Space) | Move, Scale (resize scales the whole subtree: text, strokes, radii, gap, padding), Hand. On Move, Alt while resizing does what Scale does; Alt+Shift also keeps the ratio. A multi-selection scales / turns as one unit → [RENDERING/02](../RENDERING/02-layers-hit-testing.md) | `canvas/Canvas.tsx`, `canvas/scale.ts` |
| Shapes | R · O | Rectangle, Ellipse, Polygon, Icons and logos… (opens Assets), Script (soon), Import image or SVG (Ctrl+Shift+K), Import Figma (soon). Ctrl+V on the canvas imports a clipboard image / SVG markup; layers copied in-app win while the `archadev:layers` mark is still on the clipboard | `lib/importers.ts`, `lib/commands.ts` |
| Pen | P | Click points, drag for curves, click first point to close, Enter/Esc finish, Backspace undoes a point | `canvas/pen.ts` |
| Text · Frame | T · F | Text tool places a 240 px `auto-height` box (typing wraps, never widens; corners scale font; sides rewrap). Any layer turns with the knob above it or ↻ | `canvas/Canvas.tsx`, `canvas/TextEditor.tsx` |
| Sticky note | S | Click/drag on the page; edits in place | |
| Web page | B | Live page on the page; double-click to scroll/click inside, Esc leaves; URL bar above when selected | `canvas/EmbedLayer.tsx` |
| Connector | L | Drag from a layer to another (the top-level layer under the pointer; Ctrl = the deepest); release on empty canvas for a free end. Select a connector to drag its end handles onto other layers; the Design panel switches it elbow/straight, radius and caps | `canvas/Canvas.tsx`, `canvas/overlay.ts` |
| Comment | C | Pins + threads; right panel becomes Comments | `canvas/CommentsLayer.tsx`, `ui/CommentsPanel.tsx` |
| Variables | | Floating table: name, typed value, duplicate/delete, add colour/number/string | `ui/RailPanels.tsx` |
| Assets | Shift+I | Icons from lucide, Tabler, Phosphor, Heroicons, brand logos and My icons (upload SVG/PNG); click or drag onto the canvas → [DESIGN_SYSTEM/05](../DESIGN_SYSTEM/05-icons-assets.md) | `ui/AssetsPanel.tsx`, `lib/assets.ts` |
| Find layer | Ctrl+F | Search names, text and URLs; Enter selects + zooms | `ui/RailPanels.tsx` |

Image import keeps pixels in the node (downscaled to 2048 px); SVG becomes a frame of vectors when it has no rotation, text, gradients or `<use>`, else an image. Planned: pencil, line/arrow/star, section and device presets, components entry, `…` menu.

A tool is `{ id, cursor, onPointerDown/Move/Up, onKey }` producing ops through the core client — never mutating the view model directly except as optimistic pending ops.

## Collapsible Sidebars

| Rule | Detail |
|---|---|
| Toggle | Left: Ctrl+\ or the tool-rail top button. Right: Ctrl+Shift+\ (`e.code === 'Backslash'`), header button; a floating "Design" button reopens it |
| Layout | Wrapper animates `width` to 0 and carries its own 8px gutter; the inner column keeps a fixed width so nothing reflows mid-animation. Canvas follows via its ResizeObserver |
| State | `leftOpen` / `rightOpen` in the view store, remembered in localStorage (`archa.leftOpen`, `archa.rightOpen`), try/catch, default open |
| Chat composer | Thread lives in the left card; the composer is its own card below (agent colour dot, violet send, target-document chip). Suggestion chips fill `chatDraft`, never send |

## Left Menu

Header row (`LeftTab` in the store): **Chat** on the left (also active while History is open), **Layers · Components · Slides · Library** right-aligned. No History or collapse button in this row — History opens from the chat header, collapsing from the tool rail / Ctrl+\. Non-chat tabs get a title row.

| Tab | Content | Code |
|---|---|---|
| Chat | Current conversation (`chatThread`; null = new). Header: History, New chat; Team (orchestrate threads) opens the full-window team view → [AGENT_BRIDGE/06](../AGENT_BRIDGE/06-orchestrate.md) | `ui/ChatPanel.tsx`, `ui/OrchestraView.tsx` |
| History | Conversations of this document, newest first (`chatThreads()`), open = resume, two-click delete | `ui/HistoryPanel.tsx` |
| Layers | Tree; components/instances show a violet icon | `ui/LayersPanel.tsx` |
| Components | Make from selected frame, description (agents read it), Insert, Sync, Publish, Unmake; instance bar: Reset / Go to main / Detach | `ui/ComponentsPanel.tsx` |
| Slides | Visible top-level frames as thumbnails (height capped at 420): click = select + zoom, drag-and-drop = reorder, hover = duplicate/delete. **Slide view** opens the slide editor → [05](./05-slides-view.md) | `ui/SlidesPanel.tsx`, `ui/SlidesView.tsx` |
| Library | Global library items with search; click inserts (main first, then instances); two-click remove | `ui/LibraryPanel.tsx` |

Thumbnails: `lib/thumbs.ts` renders with `renderNodePng`, cached by subtree hash, debounced 250 ms.

---

## Panels

| Panel | Content |
|---|---|
| Layers | Virtualised tree → [RENDERING/02](../RENDERING/02-layers-hit-testing.md) |
| Design | **Built 0.5:** name + type icon · Create component / instance actions · **Context** (note for agents, `meta.context`) · Alignment (6 edges, distribute for 3+; a child of auto layout sets the parent's align/justify) · Position (+ ignore auto layout) · Auto layout (direction, 9-dot placement, gap, space between/around, padding per axis or side) · Dimensions (W/H, Fill / Hug checkboxes; typing a size makes the axis fixed) · Appearance · Text · Fill (hex + %) · Stroke · Effects (drop/inner shadow, layer/background blur) · Code (copy / export HTML + Tailwind or CSS) · Export. Arrange logic lives in `@archa/core` `arrange.ts`, shared with agents. Target adds variable pickers, theme switcher |
| Inspect | Computed values + variable behind each; live DOM styles for code frames |
| Variables | → [DESIGN_SYSTEM/01](../DESIGN_SYSTEM/01-variables-themes.md) |
| Issues | Lint for the current page |
| Activity / Comments | → [AGENT_BRIDGE/04](../AGENT_BRIDGE/04-review-loop.md) |

## Workspaces

| Workspace | Surface |
|---|---|
| Design | Canvas |
| Inspect | One code frame live; pointers Select / Comment / Interact |
| History | Overlay over either: rounds scrubber, before/after |

---

## Context Menu

Right-click on the canvas picks like a click (a hit inside the selection keeps it), then `ui/ContextMenu.tsx` opens at the pointer; items call `lib/commands.ts`. Esc, outside click, a wheel outside it or blur close it. Taller than the window → it scrolls; Settings ▸ opens fixed beside its row so the scroll does not clip it.

| Target | Items |
|---|---|
| Empty canvas | Paste here (in-app layers, top-left at the pointer, into the frame under it) · Select all · Zoom to fit · Settings ▸ |
| Selection | Copy · Paste here · Duplicate · Bring to front Ctrl+] / Send to back Ctrl+[ · Group Ctrl+G · Frame Ctrl+Alt+G · Ungroup Ctrl+Shift+G (groups and plain frames; rules → [DOCUMENT_MODEL/01 → Groups](../DOCUMENT_MODEL/01-nodes-properties.md#groups)). Right-clicking a Layers row opens the same menu for that row · Add / Remove auto layout Shift+A / Shift+Alt+A · Create component Ctrl+Alt+K (one plain frame) · Delete · Settings ▸ |
| Settings ▸ | Show pixel grid (1px lines from zoom 8×, `pixelGrid`, localStorage `archa.pixelGrid`) · Open settings… |

Groups refit to the union of their children on every commit (core `fit.ts`). Not built: Copy as, Paste to replace, flip, snapping.

## App Menu

Clicking the ArchaDev mark in the title bar opens `ui/AppMenu.tsx`, a Figma-style main menu built from the same `Entry` rows as the context menu: File ▸ (New, Open, Open folder, Save, Save as, Export… `Ctrl+Shift+E`, Close file) · Edit ▸ (Undo, Redo, Copy, Paste, Duplicate, Delete, Select all) · View ▸ (Sidebar, Design panel, Browser, Pixel grid toggles; zoom) · Import ▸ (Image or SVG; .pen and Figma off, "Not built yet") · Export selection ▸ (every `EXPORT_KINDS` format; off with no selection, code export off for several layers) · Settings… · Help ▸ About. Items only call existing store / command / importer actions; an item with no backend is off with its reason as the tooltip (`hint`).

## Contextual Toolbars

`ui/toolbars/ContextToolbar.tsx` floats over the canvas and under the slide-editor top bar for the active selection (`livePatch.ts` previews slider drags and commits one undo step on release; `ui/toolbars/parts.tsx` + `common.tsx` share `Bar`, `Pop`, `Transparency`, `Radius`, `Border`, `Effects`):

| Selection | Toolbar | Controls |
|---|---|---|
| `text` | `ui/TextToolbar.tsx` | Font, size −/+, colour, B/I/U/S, case, align, list, spacing, transparency, **Effects** (`ui/TextEffectsPanel.tsx`: 9 effects + Shape → Curve), `LayerActions` |
| `image` | `ui/toolbars/ImageToolbar.tsx` | Replace, crop (% edges), flip H/V, adjust (brightness, contrast, saturation, black & white, blur), corner rounding, border, transparency, effects, `LayerActions` |
| `frame`, `rect`, `ellipse`, `polygon`, `sticky` | `ui/toolbars/ShapeToolbar.tsx` | Fill/background colour, border (`none`/`solid`/`dashed`/`dotted`, weight, colour — except sticky), corner rounding (`frame`/`rect`), transparency, effects, auto-layout popover (`frame`: direction, gap, padding, align, distribute), `LayerActions` |
| `embed` | `ui/toolbars/EmbedToolbar.tsx` | URL bar, refresh (`reloadEmbed`), Interact toggle, Phone/Tablet/Desktop presets, rounding, transparency, effects, `LayerActions` |
| Multi / locked / other | `ui/toolbars/LayerActions.tsx` | Bring forward, send backward, lock/unlock, duplicate, delete |

## Shortcuts

Registry `lib/shortcuts.ts`: id, default keys per platform, scope (global / canvas / text). Remappable in Settings; `?` opens the cheatsheet. Ctrl+K palette, Ctrl+L handoff.

<!-- backlinks:start — generated by `node scripts/gen-backlinks.mjs`; do not edit by hand -->

---

**Linked from:** [APP_UI/04](./04-design-panel.md) · [APP_UI/05](./05-slides-view.md)

**Code:** [`apps/desktop/src/renderer/App.tsx`](../../../apps/desktop/src/renderer/App.tsx) · [`apps/desktop/src/renderer/canvas/Canvas.tsx`](../../../apps/desktop/src/renderer/canvas/Canvas.tsx) · [`apps/desktop/src/renderer/canvas/pen.ts`](../../../apps/desktop/src/renderer/canvas/pen.ts) · [`apps/desktop/src/renderer/canvas/scale.ts`](../../../apps/desktop/src/renderer/canvas/scale.ts) · [`apps/desktop/src/renderer/index.html`](../../../apps/desktop/src/renderer/index.html) · [`apps/desktop/src/renderer/lib/commands.ts`](../../../apps/desktop/src/renderer/lib/commands.ts) · [`apps/desktop/src/renderer/lib/livePatch.ts`](../../../apps/desktop/src/renderer/lib/livePatch.ts) · [`apps/desktop/src/renderer/lib/store.ts`](../../../apps/desktop/src/renderer/lib/store.ts) · [`apps/desktop/src/renderer/lib/thumbs.ts`](../../../apps/desktop/src/renderer/lib/thumbs.ts) · [`apps/desktop/src/renderer/main.tsx`](../../../apps/desktop/src/renderer/main.tsx) · [`apps/desktop/src/renderer/ui/AppMenu.tsx`](../../../apps/desktop/src/renderer/ui/AppMenu.tsx) · [`apps/desktop/src/renderer/ui/ArchaLogo.tsx`](../../../apps/desktop/src/renderer/ui/ArchaLogo.tsx) · [`apps/desktop/src/renderer/ui/AssetsPanel.tsx`](../../../apps/desktop/src/renderer/ui/AssetsPanel.tsx) · [`apps/desktop/src/renderer/ui/ChatPanel.tsx`](../../../apps/desktop/src/renderer/ui/ChatPanel.tsx) · [`apps/desktop/src/renderer/ui/ContextMenu.tsx`](../../../apps/desktop/src/renderer/ui/ContextMenu.tsx) · [`apps/desktop/src/renderer/ui/LayersPanel.tsx`](../../../apps/desktop/src/renderer/ui/LayersPanel.tsx) · [`apps/desktop/src/renderer/ui/LeftPanel.tsx`](../../../apps/desktop/src/renderer/ui/LeftPanel.tsx) · [`apps/desktop/src/renderer/ui/OrchestraView.tsx`](../../../apps/desktop/src/renderer/ui/OrchestraView.tsx) · [`apps/desktop/src/renderer/ui/ProjectMenu.tsx`](../../../apps/desktop/src/renderer/ui/ProjectMenu.tsx) · [`apps/desktop/src/renderer/ui/RailPanels.tsx`](../../../apps/desktop/src/renderer/ui/RailPanels.tsx) · [`apps/desktop/src/renderer/ui/SettingsDialog.tsx`](../../../apps/desktop/src/renderer/ui/SettingsDialog.tsx) · [`apps/desktop/src/renderer/ui/SlidesPanel.tsx`](../../../apps/desktop/src/renderer/ui/SlidesPanel.tsx) · [`apps/desktop/src/renderer/ui/TextEffectsPanel.tsx`](../../../apps/desktop/src/renderer/ui/TextEffectsPanel.tsx) · [`apps/desktop/src/renderer/ui/TextToolbar.tsx`](../../../apps/desktop/src/renderer/ui/TextToolbar.tsx) · [`apps/desktop/src/renderer/ui/TitleBar.tsx`](../../../apps/desktop/src/renderer/ui/TitleBar.tsx) · [`apps/desktop/src/renderer/ui/toolbars/common.tsx`](../../../apps/desktop/src/renderer/ui/toolbars/common.tsx) · [`apps/desktop/src/renderer/ui/toolbars/ContextToolbar.tsx`](../../../apps/desktop/src/renderer/ui/toolbars/ContextToolbar.tsx) · [`apps/desktop/src/renderer/ui/toolbars/EmbedToolbar.tsx`](../../../apps/desktop/src/renderer/ui/toolbars/EmbedToolbar.tsx) · [`apps/desktop/src/renderer/ui/toolbars/ImageToolbar.tsx`](../../../apps/desktop/src/renderer/ui/toolbars/ImageToolbar.tsx) · [`apps/desktop/src/renderer/ui/toolbars/LayerActions.tsx`](../../../apps/desktop/src/renderer/ui/toolbars/LayerActions.tsx) · [`apps/desktop/src/renderer/ui/toolbars/parts.tsx`](../../../apps/desktop/src/renderer/ui/toolbars/parts.tsx) · [`apps/desktop/src/renderer/ui/toolbars/ShapeToolbar.tsx`](../../../apps/desktop/src/renderer/ui/toolbars/ShapeToolbar.tsx) · [`apps/desktop/src/renderer/ui/ToolRail.tsx`](../../../apps/desktop/src/renderer/ui/ToolRail.tsx) · [`apps/desktop/src/renderer/ui/ZoomBar.tsx`](../../../apps/desktop/src/renderer/ui/ZoomBar.tsx)
<!-- backlinks:end -->
