# Code Map — 01: Main, Preload, CLI, Build

← [CODE_MAP.md](../CODE_MAP.md) | [Blueprint INDEX](../INDEX.md) | [02 — Core host →](./02-core-host.md)

Each row: file → what it does → the blueprint docs that govern it. Links are relative to this file.

---

## Electron main process — `apps/desktop/src/main/`

| File | Does | Governed by |
|---|---|---|
| [`main/index.ts`](../../../apps/desktop/src/main/index.ts) | Windows (one per context: a project folder or public, `window:context`), argv → open intent (tolerates Chromium's reordered second-instance argv), single-instance lock, quit waits for the core host's flush, spawns the core host `utilityProcess` with a clean env (strips `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `ORCA_*`), relays core ↔ browser bridge, guards `<webview>` (embed nodes), dialogs | [ARCHITECTURE/01](../ARCHITECTURE/01-processes.md), [ARCHITECTURE/03](../ARCHITECTURE/03-startup-lifecycle.md), [ENTRY_POINTS/01](../ENTRY_POINTS/01-cli-single-instance.md), [BROWSER](../BROWSER.md) |
| [`main/update-gate.ts`](../../../apps/desktop/src/main/update-gate.ts) | `probeWindows`: merges every window's unsaved documents / running agents before a restart or install-on-quit | [APP_UI/06](../APP_UI/06-updates.md) |
| [`main/updater.ts`](../../../apps/desktop/src/main/updater.ts) | Auto-update state machine around `electron-updater` (injected): launch check after 30 s + every 4 h, quiet background errors, manual-check errors, install only when ready; wired in `main/index.ts` (`update:*` IPC, OS notification, `<logs>/updater.log`) | [APP_UI/06](../APP_UI/06-updates.md) |
| [`main/browser.ts`](../../../apps/desktop/src/main/browser.ts) | `BrowserManager` (one per window): agent-driven browser tabs as `WebContentsView`s in their own session, driven over CDP; one tab per agent session; `source` (DOM, raw HTML, CSS, JS, network log) | [BROWSER](../BROWSER.md) |
| [`main/capture.ts`](../../../apps/desktop/src/main/capture.ts), [`main/capture-page.ts`](../../../apps/desktop/src/main/capture-page.ts) | `capturePage`: hidden desktop + mobile windows in parallel, in-page measurement (sections, copy, tokens, layout tree), tiles → section PNGs, assets, cache per URL | [BROWSER/05](../BROWSER/05-capture.md) |
| [`main/website.ts`](../../../apps/desktop/src/main/website.ts) | Website export writer: pictures shrunk / re-encoded, Google Fonts saved locally, files + .zip | [RENDERING/06](../RENDERING/06-website-export.md) |
| [`main/assets-protocol.ts`](../../../apps/desktop/src/main/assets-protocol.ts) | `archa-asset://` protocol: `file/<path>` serves images from `<name>-asset/` folders and `ARCHA_HOME/runtime` (staged PDF references too), `remote/<url>` proxies web images — all with CORS so canvases stay exportable | [FILE_FORMATS/01](../FILE_FORMATS/01-archa.md) |
| [`main/asset-paths.ts`](../../../apps/desktop/src/main/asset-paths.ts) | `allowedAssetFile` (which files the protocol may serve) and `ASSET_MIME` — pure, tested without Electron | [FILE_FORMATS/01](../FILE_FORMATS/01-archa.md) |
| [`main/browser-page.ts`](../../../apps/desktop/src/main/browser-page.ts) | `PAGE_LIB`: in-page helper (`window.__archa`) injected before each browser action | [BROWSER](../BROWSER.md) |
| [`main/browser-partition.ts`](../../../apps/desktop/src/main/browser-partition.ts) | `BROWSER_PARTITION` = `persist:archa-browser`, the one on-disk storage partition of every window's browser | [BROWSER](../BROWSER.md#sessions) |
| [`main/browser-hub.ts`](../../../apps/desktop/src/main/browser-hub.ts) | `BrowserHub` (one `BrowserManager` per window, released on close), `windowForProject` (document's project → its window, never another's), `emptyBrowserState` | [BROWSER](../BROWSER.md#sessions) |
| [`main/browser-url.ts`](../../../apps/desktop/src/main/browser-url.ts) | `normalizeUrl` / `addressToUrl` / `searchUrl`: host → http(s), path → file://, refuses `javascript:`; Google web/Images URLs | [BROWSER](../BROWSER.md) |
| [`main/browser-image.ts`](../../../apps/desktop/src/main/browser-image.ts) | `fetchImage` (browser session, referer, sniffed type), `saveImage` (ARCHA_HOME/downloads), `prepareImage` (canvas copy ≤ 2048 px + preview; WebP/GIF/AVIF decoded in a hidden page) | [BROWSER](../BROWSER.md#images) |
| [`main/embed-shot.ts`](../../../apps/desktop/src/main/embed-shot.ts) | `embed:screenshot`: JPG of a canvas web page (`wide` at 1440 × 900 or `object` as shown) via the guest's CDP, then a save dialog | [RENDERING/01](../RENDERING/01-canvaskit-pipeline.md) |
| [`main/models.ts`](../../../apps/desktop/src/main/models.ts) | `ml:segment` behind the scenes: downloads the background model into `cache/models` (progress → `model:progress`), starts / idles out the ML host | [RENDERING/04](../RENDERING/04-background-removal.md) |
| [`main/ml-host.ts`](../../../apps/desktop/src/main/ml-host.ts) | ML host `utilityProcess`: ONNX Runtime (CPU) runs BiRefNet on a 1024² RGB image, returns the mask | [RENDERING/04](../RENDERING/04-background-removal.md) |
| [`main/pdf/index.ts`](../../../apps/desktop/src/main/pdf/index.ts) | `exportPdf`: loads the multi-page HTML once, measures + plans + encodes images (cached), prints page by page with progress / cancel, writes one or per-page files | [RENDERING/05](../RENDERING/05-pdf-export.md) |
| [`main/pdf/page-scripts.ts`](../../../apps/desktop/src/main/pdf/page-scripts.ts) | JS run in the print window: MEASURE image uses, ANALYZE sources, ENCODE (crop, resample, JPEG / PNG / mask), SWAP, `showPage` | [RENDERING/05](../RENDERING/05-pdf-export.md) |
| [`main/pdf/optimize.ts`](../../../apps/desktop/src/main/pdf/optimize.ts) | `optimizePdf`: join pages, dedup streams, resample effect rasters, PNG-predictor repack, level-9 content, metadata / links, object streams | [RENDERING/05](../RENDERING/05-pdf-export.md) |
| [`main/pdf/content.ts`](../../../apps/desktop/src/main/pdf/content.ts) | Content-stream reader: where each image XObject is drawn (q / Q / cm / Do, forms) | [RENDERING/05](../RENDERING/05-pdf-export.md) |
| [`main/pdf/gray.ts`](../../../apps/desktop/src/main/pdf/gray.ts) | `grayCss`: colours in the markup → luminance for grayscale PDFs | [RENDERING/05](../RENDERING/05-pdf-export.md) |
| [`scripts/pdf-bench.ts`](../../../apps/desktop/scripts/pdf-bench.ts), [`pdf-fixture.ts`](../../../apps/desktop/scripts/pdf-fixture.ts) | Dev only: PDF size / time per preset vs the old exporter; synthetic 6-page fixture | [RENDERING/05](../RENDERING/05-pdf-export.md) |

## Preload — `apps/desktop/src/preload/`

| File | Does | Governed by |
|---|---|---|
| [`preload/index.ts`](../../../apps/desktop/src/preload/index.ts) | Forwards the core `MessagePort` via `window.postMessage` (ports cannot cross `contextBridge`); browser-pane bounds + tab state bridge | [ARCHITECTURE/02](../ARCHITECTURE/02-protocol-ipc.md), [BROWSER](../BROWSER.md) |
| [`desktop/electron-builder.yml`](../../../apps/desktop/electron-builder.yml) `publish`, [`scripts/publish-release.mjs`](../../../scripts/publish-release.mjs) | GitHub provider feed (`latest.yml`); `pnpm release:publish` uploads exe + blockmap + `latest.yml` | [APP_UI/06](../APP_UI/06-updates.md), [BEST_PRACTICE/03](../BEST_PRACTICE/03-git-changelog-release.md) |

---

## CLI — `apps/cli/`

| File | Does | Governed by |
|---|---|---|
| [`cli/src/index.ts`](../../../apps/cli/src/index.ts) | commander root: `mcp`, `status`, `browser`, `open` (full list → [05](./05-interfaces.md)) | [CLI/01](../CLI/01-commands.md), [CLI/02](../CLI/02-parity-exit-codes.md) |
| [`cli/src/connect.ts`](../../../apps/cli/src/connect.ts) | `connectCore`: reads `runtime/core.json`, connects to the core socket with the token; `CoreUnavailable` when no live core answers | [ARCHITECTURE/02](../ARCHITECTURE/02-protocol-ipc.md), [CLI/01](../CLI/01-commands.md) |
| [`cli/src/mcp.ts`](../../../apps/cli/src/mcp.ts) | `archa mcp`: `createMcpServer` from `@archa/mcp` over stdio; core = the running app, else a headless host; reads `ARCHA_RUN_ID` / `ARCHA_DOC_ID`; `--agent agy` → Gemini-safe tool list | [MCP/01](../MCP/01-transports-tools.md), [ARCHITECTURE/03](../ARCHITECTURE/03-startup-lifecycle.md) |
| [`cli/src/headless.ts`](../../../apps/cli/src/headless.ts) | `startHeadless`: `createHost` in this process, `listen('headless')` (runtime file `kind: 'headless'`), built-in skills dir, exits when stdin closes; no core.lock / handover yet | [ARCHITECTURE/03](../ARCHITECTURE/03-startup-lifecycle.md), [CLI/01](../CLI/01-commands.md) |
| [`cli/tsup.config.ts`](../../../apps/cli/tsup.config.ts) | Bundles the CLI (workspace sources and the headless host included) into one file the app spawns; QuickJS's CJS build aliased in, its wasm copied next to `archa.cjs`; pdf.js external | [STRUCTURE/01](../STRUCTURE/01-root-apps.md) |

---

## Build and config

| File | Does | Governed by |
|---|---|---|
| [`desktop/electron.vite.config.ts`](../../../apps/desktop/electron.vite.config.ts) | main / preload / renderer / core-host builds; workspace packages (incl. agents, mcp, host) bundled from TS source | [STRUCTURE/01](../STRUCTURE/01-root-apps.md) |
| [`desktop/electron-builder.yml`](../../../apps/desktop/electron-builder.yml) | Installer, `.archa` association, bundled CLI + its QuickJS wasm | [ENTRY_POINTS/02](../ENTRY_POINTS/02-os-integration.md), [BEST_PRACTICE/03](../BEST_PRACTICE/03-git-changelog-release.md) |
| [`desktop/build/installer.nsh`](../../../apps/desktop/build/installer.nsh) | NSIS: Explorer "Open this folder with Archa" on folders, folder backgrounds, drives (removed on uninstall) | [ENTRY_POINTS/02](../ENTRY_POINTS/02-os-integration.md) |
| [`package.json`](../../../package.json) | Root scripts: `dev`, `build`, `typecheck`, `lint`, `test`, `cli`, `dist`, `docs:*` | [CODE_MAP](../CODE_MAP.md) → Commands |
| [`biome.json`](../../../biome.json) | Biome lint config: recommended preset minus listed rules; `packages/core` may not import electron / react | [BEST_PRACTICE/01](../BEST_PRACTICE/01-typescript-eslint.md) |
| [`.github/workflows/ci.yml`](../../../.github/workflows/ci.yml) | CI on push / PR: frozen install, typecheck, lint, test, docs:check (ubuntu + windows) | [BEST_PRACTICE/02](../BEST_PRACTICE/02-testing.md) |
| [`tsconfig.base.json`](../../../tsconfig.base.json) | Strict compiler options for every package | [BEST_PRACTICE/01](../BEST_PRACTICE/01-typescript-eslint.md) |
| [`vitest.config.ts`](../../../vitest.config.ts) | One Vitest run over `apps/*/test` and `packages/*/test` | [BEST_PRACTICE/02](../BEST_PRACTICE/02-testing.md) |
| [`pnpm-workspace.yaml`](../../../pnpm-workspace.yaml), [`.npmrc`](../../../.npmrc) | Workspace globs; `node-linker=hoisted` (a worktree needs its own install) | [STRUCTURE/02](../STRUCTURE/02-packages.md) |
| [`CHANGELOG.md`](../../../CHANGELOG.md) | Keep a Changelog, one entry per user-visible change | [BEST_PRACTICE/03](../BEST_PRACTICE/03-git-changelog-release.md) |

## Scripts — `scripts/`

| File | Does | Governed by |
|---|---|---|
| [`scripts/gen-icon-sets.mjs`](../../../scripts/gen-icon-sets.mjs) | lucide, Tabler, Phosphor, Heroicons, Simple Icons → `packages/icons/data/*.json` (one path per icon) | [DESIGN_SYSTEM/05](../DESIGN_SYSTEM/05-icons-assets.md) |
| [`scripts/gen-fonts.mjs`](../../../scripts/gen-fonts.mjs) | Bundled OFL fonts (@fontsource) → `renderer/lib/bundled-fonts.ts` + `protocol/src/fonts.ts` | [RENDERING/01](../RENDERING/01-canvaskit-pipeline.md) |
| [`scripts/bench-chat.mjs`](../../../scripts/bench-chat.mjs) | Chat-agent benchmark: drives a running app over its core socket, three prompts (page, section, edit), first-output / total time, tool calls, revision loops, PNG per result | [AGENT_BRIDGE/08](../AGENT_BRIDGE/08-reasoning.md) |
| [`scripts/pnpm.mjs`](../../../scripts/pnpm.mjs) | Re-runs the pnpm that started a root script (`npm_execpath`), so `corepack pnpm` works with no global pnpm | [CODE_MAP](../CODE_MAP.md) → Commands |
| [`scripts/gen-backlinks.mjs`](../../../scripts/gen-backlinks.mjs) | Writes every blueprint doc's Backlinks block; `--check` also reports broken links, unmapped source files, dangling `blueprint X/NN` comments, files over 150 lines | [CODE_MAP](../CODE_MAP.md), [KNOWLEDGE](../KNOWLEDGE.md) |

<!-- backlinks:start — generated by `node scripts/gen-backlinks.mjs`; do not edit by hand -->

---

**Linked from:** — (only its hub and the indexes)
<!-- backlinks:end -->
