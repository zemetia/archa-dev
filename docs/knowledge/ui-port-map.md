# UI Port Map (Electron `1.20.0` → Tauri `2.0.0`)

Source: `D:/Project/ArchaDev/archa-dev` at `origin/main` (`333c88b`, release `1.20.0`, read-only).

Copied verbatim without refactoring, restyling, or rewriting component logic. Direct Electron/IPC calls were routed through `@archa/platform` (`getPlatform().archa`) with minimal `// TAURI-PORT:` comments. Splitting `src/legacy/` into `apps/desktop/ui/src/features/<name>/` and generated `@archa/bindings` happens in later porting stages.

## Folder Mapping

| Old path (`archa-dev` `origin/main`) | New path (`tauri-ui-port`) | Files | Notes |
| --- | --- | --- | --- |
| `apps/desktop/src/renderer/*` | `apps/desktop/ui/src/legacy/*` | 108 | Whole renderer kept intact (entry, canvas, lib, ui, styles, assets) |
| `packages/core/{src,package.json,tsconfig.json}` | `packages/legacy/core/` | 24 | Unmodified TS source; `package.json` points to `../tsconfig.base.json` |
| `packages/formats/{src,package.json,tsconfig.json}` | `packages/legacy/formats/` | 14 | Unmodified TS source; `fflate` dependency kept |
| `packages/icons/{src,data,LICENSES.md,package.json,tsconfig.json}` | `packages/legacy/icons/` | 18 | Unmodified TS source + generated JSON icon sets |
| `packages/protocol/{src,package.json,tsconfig.json}` | `packages/legacy/protocol/` | 21 | Unmodified TS source; browser entry (`index.ts`) stays Node-free |
| `packages/render/{src,package.json,tsconfig.json}` | `packages/legacy/render/` | 10 | Unmodified TS source (`DOM` + `ES2023` lib) |
| `packages/schema/{src,package.json,tsconfig.json}` | `packages/legacy/schema/` | 9 | Unmodified TS source (`zod` dependency kept) |
| `tsconfig.base.json` | `packages/legacy/tsconfig.base.json` | 1 | Shared strict TS config (`ES2023`, `Bundler`) for legacy packages |
| `apps/desktop/src/preload/index.ts` (shape + stub) | `packages/platform/src/legacy/` | 4 | `bridge.ts`, `stub-bridge.ts`, `stub-core.ts`, `not-available.ts` |

## Complete Legacy Renderer File List (`apps/desktop/ui/src/legacy/`)

- Entry & globals: `App.tsx`, `main.tsx`, `index.html`, `styles.css`, `css.d.ts`, `env.d.ts`
- Assets (`15` files): `assets/archa-logo.svg`, `assets/logos/{antigravity.png,claude.svg,figma.svg,github.svg,googlegemini.svg,linear.svg,modelcontextprotocol.svg,notion.svg,ollama.svg,openai.svg,openrouter.svg,slack.svg,vercel.svg}`
- Canvas (`9` files): `canvas/{Canvas.tsx,CommentsLayer.tsx,EmbedLayer.tsx,TextEditor.tsx,changes.ts,cursors.ts,overlay.ts,pen.ts,scale.ts}`
- Lib (`22` files): `lib/{asset-urls.ts,assets.ts,bundled-fonts.ts,chatImages.ts,chromaKey.ts,commands.ts,comments.ts,fonts.ts,geometry.ts,groupTransform.ts,importers.ts,job-queue.ts,livePatch.ts,pdf-export.ts,reference.ts,removeBackground.ts,slides.ts,snap.ts,store.ts,thumbs.ts,updates.ts,website-export.ts}`
- UI (`56` files):
  - Top-level: `ui/{AppMenu.tsx,ArchaLogo.tsx,AssetsPanel.tsx,BrowserPanel.tsx,ChatPanel.tsx,ChatTimeline.tsx,Combobox.tsx,CommentsPanel.tsx,ComponentsPanel.tsx,ContextMenu.tsx,Dropdown.tsx,ErrorBoundary.tsx,HistoryPanel.tsx,LayersPanel.tsx,LeftPanel.tsx,LibraryPanel.tsx,Markdown.tsx,OrchestraView.tsx,PdfJobsStack.tsx,ProjectMenu.tsx,RailPanels.tsx,RightPanel.tsx,SettingsDialog.tsx,SlidesPanel.tsx,SlidesView.tsx,SvgBlock.tsx,TextEffectsPanel.tsx,TextToolbar.tsx,TitleBar.tsx,ToolRail.tsx,UpdateCard.tsx,ZoomBar.tsx,controls.tsx,persona.ts}`
  - Inspector (`7` files): `ui/inspector/{ArrangeSections.tsx,FontPicker.tsx,OutputSections.tsx,PdfExportPanel.tsx,StyleSections.tsx,WebsiteExportPanel.tsx,shared.ts}`
  - Settings (`9` files): `ui/settings/{GeneralPage.tsx,Logo.tsx,McpPage.tsx,MemoryPage.tsx,ModelsPage.tsx,OtherPages.tsx,ProvidersPage.tsx,SkillsPage.tsx,kit.tsx}`
  - Toolbars (`7` files): `ui/toolbars/{ContextToolbar.tsx,EmbedToolbar.tsx,ImageToolbar.tsx,LayerActions.tsx,ShapeToolbar.tsx,common.tsx,parts.tsx}`

## `// TAURI-PORT:` Edits

Only the 12 renderer files that touched `window.archa`, Electron `MessagePort`, or Electron `<webview>` methods were edited:

1. `apps/desktop/ui/src/legacy/env.d.ts`: removed global `Window.archa` augmentation; re-exported `BrowserUiAction` from `@archa/platform`.
2. `apps/desktop/ui/src/legacy/lib/store.ts`: replaced `MessagePort` (`archa:core-port`) handshake with `getPlatform().archa.connectCore()` and replaced `window.archa.{windowContext,onOpenIntent,openProject,showOpenDialog,platform,showSaveDialog,showExportDialog,pickFolder}` with `getPlatform().archa.*`.
3. `apps/desktop/ui/src/legacy/lib/pdf-export.ts`: replaced `window.archa.{showExportDialog,onPdfProgress,exportPdf,cancelPdf}` with `getPlatform().archa.*`.
4. `apps/desktop/ui/src/legacy/lib/website-export.ts`: replaced `window.archa.{onWebsiteProgress,exportWebsite,cancelWebsite,pickFolder,websitePreviewDir}` with `getPlatform().archa.*`.
5. `apps/desktop/ui/src/legacy/lib/removeBackground.ts`: replaced `window.archa.{onModelProgress,segment}` with `getPlatform().archa.*`.
6. `apps/desktop/ui/src/legacy/lib/updates.ts`: replaced `window.archa.update.*` with `getPlatform().archa.update.*`.
7. `apps/desktop/ui/src/legacy/ui/BrowserPanel.tsx`: replaced `window.archa.browser.*` with `getPlatform().archa.browser.*`.
8. `apps/desktop/ui/src/legacy/ui/PdfJobsStack.tsx`: replaced `window.archa.{openFile,showInFolder,openHtml}` with `getPlatform().archa.*`.
9. `apps/desktop/ui/src/legacy/ui/ProjectMenu.tsx`: replaced `window.archa.openFolder` with `getPlatform().archa.openFolder`.
10. `apps/desktop/ui/src/legacy/ui/settings/SkillsPage.tsx`: replaced `window.archa.pickFolder` with `getPlatform().archa.pickFolder`.
11. `apps/desktop/ui/src/legacy/ui/settings/kit.tsx`: replaced `window.archa.openFolder` with `getPlatform().archa.openFolder`.
12. `apps/desktop/ui/src/legacy/canvas/EmbedLayer.tsx`: replaced `window.archa.embedScreenshot` with `getPlatform().archa.embedScreenshot` and guarded `el.getWebContentsId?.() ?? 0` for non-Electron webviews.

## Entry-Point, Workspace, Lint, and Boundary Wiring

- `pnpm-workspace.yaml`: added `packages/legacy/*`.
- `apps/desktop/ui/package.json`: matched old renderer dependencies (`lucide-react ^1.75.0`, `fflate ^0.8.3`, `pdfjs-dist 6.5.438`, `zod ^4.6.7`, `@fontsource-variable/* ^5.3.0`, `@fontsource/instrument-serif ^5.3.0`, plus `@archa/*` legacy workspace packages).
- `apps/desktop/ui/index.html`: set `data-theme="dark"` and pointed `<script type="module" src="/src/legacy/main.tsx">` so Tauri loads the legacy UI while `src/app/`, `src/features/`, and `src/windows/` remain intact.
- `apps/desktop/ui/tsconfig.json`: added `ES2023` lib (needed for `Array.prototype.findLastIndex` used in `legacy/lib/store.ts`).
- `scripts/check-boundaries.mjs`: scoped a temporary `isLegacyUi` (`apps/desktop/ui/src/legacy/`) exception for rule T3 (`@archa/platform` imports) only. Rule T1 (`window.archa`, `__TAURI*`, `electron`, `@tauri-apps/*`) remains strictly enforced everywhere, including `src/legacy/`.
- `biome.json`: excluded generated/data files (`packages/legacy/icons/data`, `packages/legacy/core/src/text-metrics-data.ts`, `packages/legacy/protocol/src/fonts.ts`, `apps/desktop/ui/src/legacy/lib/bundled-fonts.ts`) and added a scoped `overrides` block for `apps/desktop/ui/src/legacy/**` and `packages/legacy/**` matching the old repository's disabled lint rules (`noNonNullAssertion`, `a11y/*`, `useOptionalChain`, `useExhaustiveDependencies`, `noDescendingSpecificity`, `noArrayIndexKey`, `noAssignInExpressions`, `noCommentText`, `noConfusingVoidType`).
