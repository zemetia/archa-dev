# Legacy Electron Document and Storage Format (ArchaDev v1.x)

Reference for reading Electron ArchaDev (`D:/Project/ArchaDev/archa-dev`) documents, assets, and app state in the Rust/Tauri rewrite. All citations below are relative to the Electron repository root. Where a feature or file does not exist in code, it is marked "not found in code".

---

## 1. Windows File Locations and Local State

### 1.1 Electron `userData` vs `ARCHA_HOME`

- **Electron `userData`:** `apps/desktop/package.json` sets `"productName": "ArchaDev"` (`apps/desktop/electron-builder.yml`: `appId: dev.archa.desktop`). No code calls `app.getPath('userData')` (`apps/desktop/src/main/embed-shot.ts` only calls `app.getPath('pictures')` for an embed screenshot save-dialog default). Standard Electron places Chromium/webview partition data (`persist:archa-embed` in `apps/desktop/src/main/index.ts`) under `%APPDATA%\ArchaDev`, though exact path construction is not in app code. Renderer UI flags (`archa.showThinking`, `archa.pixelGrid`, `archa.chatMode`, `archa.rightOpen`, PDF export prefs) live in renderer `localStorage` (`apps/desktop/src/renderer/lib/store.ts`, `pdf-export.ts`).
- **ArchaDev home (`ARCHA_HOME`):** `packages/protocol/src/storage.ts` resolves `process.env.ARCHA_HOME ?? join(homedir(), '.archadev')` (on Windows, `%USERPROFILE%\.archadev`). All ArchaDev stores live here.

### 1.2 Documents and Projects

- **Public (standalone) documents:** No default folder (`not found in code`). `doc.save` without a path on a public untitled doc throws `VALIDATION`, and `dialog:open` / `dialog:save` pass no `defaultPath` (`packages/host/src/files.ts`, `apps/desktop/src/main/index.ts`).
- **Projects (`.design/`):** Any opened folder `<project>` stores its documents in `<project>/.design/<name>.archa` (`packages/host/src/projects.ts`, `docs/blueprint/FILE_FORMATS/05-design-folder-projects.md`). Passing `<dir>\.design` resolves to `<dir>`. First save of a project untitled doc uses `freeDesignPath`: sanitizes `[<>:"/\\|?*\x00-\x1f]+` to `-`, trims trailing `.` and spaces, slices to 120 chars (fallback `Untitled`), and appends ` 2`, ` 3`, ... if taken.

### 1.3 Stores under `ARCHA_HOME`

| File / Folder | Purpose & Shape | Source |
|---|---|---|
| `runtime/open-files.json` | Window context restore (no separate recent-files MRU list: `not found in code`). `{ "version": 1, "contexts": { "<key>": { "project": string \| null, "docs": [{ "path"?: string, "backup"?: string, "name"?: string }], "active"?: number } } }`. Key is `""` (public) or `normalize(projectRoot).toLowerCase()`. Max 200 docs per context. | `packages/host/src/projects.ts` |
| `settings.json` | App settings (`settingsPatchSchema.strict()`): `{ "autosave": { "enabled": true, "seconds": 45 } }` (`seconds` int `5..3600`). | `packages/host/src/projects.ts`, `packages/protocol/src/rpc.ts` |
| `libraries/<name>/` | `<name>` matches `^[A-Za-z0-9_-]{1,64}$` (default `my-library`). `library.json`: `{ "format": "archa-library", "name": string, "version": "1.0.0", "exports": { "components": string[] } }`. `components/<id>.json` (compact JSON): `{ "id", "name", "description" (""), "width", "height", "node": NodeInput, "publishedAt" (0) }`. Optional `components/<id>.png`. | `packages/host/src/stores/library.ts` |
| `icons/custom.json` | Compact JSON, quarantined on schema error as `custom.json.broken-<ts>`: `{ "format": "archa-icons", "icons": [{ "name" (1..80), "width" (0..10000), "height" (0..10000), "node": NodeInput, "addedAt": number, "preview"?: string ("data:image/...", max 1500000) }] }`. | `packages/host/src/stores/icons.ts`, `packages/protocol/src/rpc.ts` |
| `runtime/core.json` | Active core host announcement (mode `0600`): `{ "pid": number, "socket": "\\\\.\\pipe\\archadev-core-<USERNAME>[-<sha1_8>]", "token": string, "startedAt": number, "kind": "app" \| "headless" }`. | `packages/host/src/socket.ts`, `packages/protocol/src/storage.ts` |
| Other `ARCHA_HOME` paths | `profiles/accounts.json`, `skills.json`, `skills/`, `mcp.json`, `memory/`, `chats/sessions.json`, `runtime/data/<docId>/`, `runtime/backups/`, `runtime/screenshots/`, `runtime/reference/`, `cache/models/`. | `packages/protocol/src/storage.ts` |

### 1.4 Autosave, Backups, Drafts, and Lock Files

- **Autosave (`packages/host/src/files.ts`):** Runs only when host starts with `windows: true`. Triggers every `settings.autosave.seconds` (default 45 s; blueprint `FILE_FORMATS/01` mentions 2 s, which is not in code), on `agent.done` / `chat.run` completion, and on quit (`before-quit` waits up to 5 s). Dirty docs with a `filePath` or `project` save atomically via `<target>.tmp` then `rename` over `<target>`. Note: blueprint `FILE_FORMATS/01` mentions `<path>.bak`, which `files.ts` does not write (`not found in code`).
- **Backups:** Dirty public untitled docs (no `filePath`, `project === null`), or dirty docs on quit with autosave off or save failure, are written as `.archa` files to `ARCHA_HOME/runtime/backups/<safeSegment(docId, 'doc')>.archa` (via `.tmp` + `rename`). `writeOpenFiles` deletes unreferenced `.archa` files in `runtime/backups/`.
- **Drafts:** Separate draft files on disk: `not found in code`.
- **Lock files:** Document or host lock files: `not found in code` (`apps/cli/src/headless.ts` notes `core.lock` is not built yet; `apps/desktop/src/main/index.ts` uses `app.requestSingleInstanceLock()`).

---

## 2. The `.archa` Container

Implemented in `packages/formats/src/archa.ts` using `fflate` (`zipSync` / `unzipSync`), deflate level 6 (`{ level: 6 }`) on every entry, UTF-8 JSON formatted with 2-space indent and trailing `\n`. Planned zip entries from `docs/blueprint/FILE_FORMATS/01-archa.md` (`components/`, `assets/`, `comments.json`, `thumbnail.png`) are not built.

### 2.1 Zip Entries and JSON Shapes

1. `manifest.json` (validated by `archaManifestSchema` in `packages/schema/src/document.ts`):
   ```json
   {
     "format": "archa",
     "formatVersion": 5,
     "id": "docIdString",
     "name": "Document Name",
     "createdWith": "archadev",
     "pages": [
       { "id": "pageId", "name": "Page 1", "rootId": "rootNodeId", "entry": "pages/pageId.json" }
     ]
   }
   ```
2. `document.json`:
   ```json
   {
     "meta": { "id": "docIdString", "name": "Document Name", "formatVersion": 5, "createdWith": "archadev" },
     "variables": [],
     "comments": []
   }
   ```
   On decode, `meta.id`, `meta.name`, and `meta.createdWith` come from `manifest.json` (not `document.json`'s `meta`), and `meta.formatVersion` is set to `FORMAT_VERSION` (`5`).
3. `pages/<pageId>.json` (located via `p.entry` from `manifest.json`):
   ```json
   {
     "rootId": "rootNodeId",
     "nodes": {
       "nodeIdA": { "id": "nodeIdA", "type": "page", "..." : "..." }
     }
   }
   ```

### 2.2 Per-Page Splitting and ID Generation

- **Splitting:** `encodeArcha` calls `collectSubtree(data.nodes, p.rootId)`, walking `children` depth-first from `p.rootId`, sorting collected IDs lexicographically (`ids.sort()`), and writing `nodes[id]` in sorted key order. Unreachable/orphaned nodes are omitted on encode. `decodeArcha` merges `page.nodes` from every `m.pages` entry into one flat `Record<string, Node>`.
- **IDs (`packages/schema/src/ids.ts`):** `newId(size = 10)` draws 10 random bytes via `crypto.getRandomValues` and maps `b % 62` into `0-9a-zA-Z`. Fixtures may use custom strings like `root000001`.

### 2.3 `FORMAT_VERSION` History and Migrations

`FORMAT_VERSION = 5` in `packages/schema/src/document.ts`:

| Version | Added / Changed | Migration in `packages/formats/src/migrations/archa/` |
|---|---|---|
| `1` | Initial format (`page`, `frame`, `group`, `rect`, `ellipse`, `text`; no `variables` or `comments` in `document.json`). | - |
| `2` | `polygon`, `path`, `image`, `sticky`, `embed` nodes; `variables` and `comments` arrays in `document.json`. | `v1ToV2`: sets `document.variables = []` and `document.comments = []` (overwriting if present). |
| `3` | `inner-shadow`, `layer-blur`, `background-blur` effects; `justify: "space-around"`; `connector` node (`DOCUMENT_MODEL/01-nodes-properties.md`). | `v2ToV3`: identity (`return raw`). |
| `4` | `linear-gradient`, `radial-gradient`, `image` paints; text `spans`; node `bindings`; grid frame fields (`wrap`, `lineGap`). | `v3ToV4`: identity (`return raw`). |
| `5` | Image `src` (on `image` nodes and `image` paints) may use `asset:` references into `<name>-data/assets/` (`<name>-asset/` pre-1.7.3). | `v4ToV5`: identity (`return raw`). `DocumentFiles.openFile` calls `externalizeData` after decode to write `data:` URLs to disk and marks doc dirty. |

- **Newer `formatVersion`:** If `manifest.formatVersion > FORMAT_VERSION`, `decodeArcha` throws `FormatError("File format X is newer than this app (5). Update ArchaDev.")`.
- **Invalid nodes:** `decodeArcha` throws `FormatError` on the first invalid node or variable/comment. Blueprint `FILE_FORMATS/03` mentions per-node quarantine, which is not implemented in `packages/formats/src/archa.ts`.

---

## 3. The Node Model

Defined in `packages/schema/src/nodes.ts`, `color.ts`, `variables.ts`.

**Zod stripping rule:** All schemas in `packages/schema/src/` use `z.object(...)` without `.passthrough()` or `.strict()`. Unknown fields in `manifest.json`, nodes, paints, strokes, effects, spans, `textEffect`, `connectorEnd`, `variables`, `comments`, or `color` are silently stripped on load/parse by the old app.

### 3.1 Base, Visual, and Container Field Groups

- **Base** (all 12 node types):
  - `id`: `string` (`min(1)`), required
  - `type`: string literal, required
  - `name`: `string`, required
  - `parentId`: `string | null` (`min(1)` if string), required
  - `x`: `number`, default `0`
  - `y`: `number`, default `0`
  - `width`: `number` (`>= 0`), default `100`
  - `height`: `number` (`>= 0`), default `100`
  - `visible`: `boolean`, default `true`
  - `locked`: `boolean`, default `false`
  - `opacity`: `number` (`0..1`), default `1`
  - `rotation`: `number` (`-360..360`, deg clockwise around box center), default `0`
  - `sizing`: `{ horizontal: "fixed" | "hug" | "fill", vertical: "fixed" | "hug" | "fill" }`, default `{ horizontal: "fixed", vertical: "fixed" }`
  - `absolute`: `boolean`, default `false`
  - `meta`: `Record<string, unknown>`, default `{}`
  - `bindings`: `Record<string, string>`, optional (property path, e.g. `"fills.0.color"`, `"cornerRadius"`, `"padding"`, `"spans.0.fills.0.color"`, mapped to variable `id`)
- **Visual** (`frame`, `rect`, `ellipse`, `text`, `polygon`, `path`, `image`, `sticky`):
  - `fills`: `Paint[]`, default `[]` (bottom-to-top; last paint is on top)
  - `strokes`: `Stroke[]`, default `[]`
  - `effects`: `Effect[]`, default `[]`
- **Container** (`page`, `frame`, `group`):
  - `children`: `string[]` (`min(1)` each), default `[]` (z-order)

### 3.2 Node Types

| Type | Extra Fields (beyond Base, Visual*, Container*) | Type & Constraints | Default |
|---|---|---|---|
| `page` | *(Base + Container)* | - | - |
| `group` | *(Base + Container)* | - | - |
| `ellipse` | *(Base + Visual)* | - | - |
| `rect` | *(Base + Visual)* `cornerRadius` | `number >= 0` | `0` |
| `frame` | *(Base + Visual + Container)* `cornerRadius`, `clip`, `layout`, `gap`, `padding`, `align`, `justify`, `wrap`, `lineGap` | `cornerRadius`: `number >= 0`; `clip`: `boolean`; `layout`: `"none"\|"row"\|"column"`; `gap`: `number >= 0`; `padding`: `{ top, right, bottom, left }` (`>= 0`); `align`: `"start"\|"center"\|"end"`; `justify`: `"start"\|"center"\|"end"\|"space-between"\|"space-around"`; `wrap`: `int 0..100`; `lineGap`: `number >= 0 \| null` | `0`, `true`, `"none"`, `0`, `{top:0,right:0,bottom:0,left:0}`, `"start"`, `"start"`, `0`, `null` |
| `text` | *(Base + Visual)* `text`, `fontFamily`, `fontSize`, `fontWeight`, `lineHeight`, `letterSpacing`, `textAlign`, `textSizing`, `fontStyle`, `underline`, `strikethrough`, `textCase`, `list`, `textEffect`, `curve`, `spans` | `text`: `string`; `fontFamily`: `string`; `fontSize`: `number >= 1`; `fontWeight`: `int 100..900`; `lineHeight`: `number >= 0.5`; `letterSpacing`: `number`; `textAlign`: `"left"\|"center"\|"right"`; `textSizing`: `"fixed"\|"auto-width"\|"auto-height"`; `fontStyle`: `"normal"\|"italic"`; `underline`/`strikethrough`: `boolean`; `textCase`: `"none"\|"upper"\|"lower"\|"title"`; `list`: `"none"\|"bullet"\|"number"`; `textEffect`: `TextEffect \| null`; `curve`: `number -100..100`; `spans`: `TextSpan[]` | `""`, `"Inter"`, `16`, `400`, `1.3`, `0`, `"left"`, `"auto-width"`, `"normal"`, `false`, `false`, `"none"`, `"none"`, `null`, `0`, `[]` |
| `polygon` | *(Base + Visual)* `sides` | `int 3..64` | `3` |
| `path` | *(Base + Visual)* `d`, `viewBox`, `fillRule`, `lineCap`, `lineJoin` | `d`: `string`; `viewBox`: `{ x: number, y: number, width: number >= 0, height: number >= 0 }`; `fillRule`: `"nonzero"\|"evenodd"`; `lineCap`: `"butt"\|"round"\|"square"`; `lineJoin`: `"miter"\|"round"\|"bevel"` | `d`: required, `viewBox`: required, `"nonzero"`, `"round"`, `"round"` |
| `image` | *(Base + Visual)* `src`, `fit`, `cornerRadius` | `src`: `string`; `fit`: `"fill"\|"fit"\|"crop"`; `cornerRadius`: `number >= 0` | `src`: required, `"crop"`, `0` |
| `sticky` | *(Base + Visual)* `text`, `fontSize` | `text`: `string`; `fontSize`: `number >= 1` | `""`, `16` |
| `embed` | *(Base)* `url`, `cornerRadius` | `url`: `string`; `cornerRadius`: `number >= 0` | `""`, `12` |
| `connector` | *(Base)* `start`, `end`, `routing`, `cornerRadius`, `startCap`, `endCap`, `strokes`, `points` | `start`/`end`: `ConnectorEnd`; `routing`: `"elbow"\|"straight"`; `cornerRadius`: `number >= 0`; `startCap`/`endCap`: `"none"\|"arrow"\|"dot"`; `strokes`: `Stroke[]`; `points`: `{ x: number, y: number }[]` | `{nodeId:null,side:"auto",x:0,y:0}`, `{nodeId:null,side:"auto",x:100,y:0}`, `"elbow"`, `8`, `"none"`, `"arrow"`, `[]`, `[]` |

### 3.3 Sub-Structures (Color, Paints, Strokes, Effects, Spans, Connectors, Variables, Comments)

- **Color (`color.ts`):** `{ l: number (0..1), c: number (0..0.5), h: number (degrees), a: number (0..1, default 1) }` (oklch).
- **Paints (`paintSchema`):**
  - `solid`: `{ type: "solid", color: Color, visible?: boolean (true) }`
  - `linear-gradient`: `{ type: "linear-gradient", stops: GradientStop[] (min 2), angle?: number (180, CSS deg), visible?: boolean (true) }`
  - `radial-gradient`: `{ type: "radial-gradient", stops: GradientStop[] (min 2), center?: { x: number, y: number } ({0.5, 0.5}), radius?: { x >= 0, y >= 0 } ({0.5, 0.5}), visible?: boolean (true) }`
  - `image`: `{ type: "image", src: string, fit?: "fill"|"fit"|"crop"|"tile" ("crop"), scale?: number (>0, 1), opacity?: number (0..1, 1), visible?: boolean (true) }`
  - `GradientStop`: `{ position: number (0..1), color: Color }`
- **Strokes (`strokeSchema`):** `{ color: Color, width?: number (>=0, 1), align?: "inside"|"center"|"outside" ("inside"), visible?: boolean (true) }`.
- **Effects (`effectSchema`):**
  - `drop-shadow` / `inner-shadow`: `{ type, x?: number (0), y?: number (4), blur?: number (>=0, 12), color: Color, visible?: boolean (true) }`
  - `layer-blur` / `background-blur`: `{ type, radius?: number (>=0, 8), visible?: boolean (true) }`
- **Text Spans (`textSpanSchema`):** `{ start: int >= 0, end: int >= 0, fills?: Paint[], fontFamily?: string, fontSize?: number >= 1, fontWeight?: int 100..900, fontStyle?: "normal"|"italic", letterSpacing?: number, underline?: boolean, strikethrough?: boolean }`. Ranges are `[start, end)` UTF-16 offsets into `text`.
- **Text Effect (`textEffectSchema`):** `{ type: "drop"|"glow"|"echo"|"outline"|"background"|"splice"|"hollow"|"neon"|"glitch", color?: Color, offset?: 0..100 (50), direction?: -180..180 (45), blur?: 0..100 (0), transparency?: 0..100 (60), thickness?: 0..100 (50), roundness?: 0..100 (50), spread?: 0..100 (50), intensity?: 0..100 (50) }`.
- **ConnectorEnd (`connectorEndSchema`):** `{ nodeId?: string|null (null), side?: "auto"|"top"|"right"|"bottom"|"left" ("auto"), x?: number (0), y?: number (0) }`. `x`/`y` are parent coordinates, updated while attached (`packages/core/src/connectors.ts`).
- **Variables (`variables.ts`):** `{ id: string (min 1), name: string (min 1), type: "color"|"number"|"string", value: Color | number | string }`.
- **Comments (`variables.ts`):** `{ id: string (min 1), nodeId?: string|null (null), x: number, y: number, resolved?: boolean (false), messages: [{ id: string (min 1), author: string, text: string, ts: number }] (min 1) }`.

---

## 4. Assets and `<name>-data/` Folder

Implemented in `packages/protocol/src/assets.ts` and `packages/protocol/src/storage.ts`.

- **Folder path:** For `<dir>/<stem>.archa`, the data folder is `<dir>/<stem>-data/` (unsaved documents: `ARCHA_HOME/runtime/data/<safeSegment(docId, 'doc')>/`).
- **Asset references (`asset:`):** Image nodes (`image.src`) and image paints (`paint.src`) use `asset:<subpath>` (typically `asset:images/<sha256_24>.<ext>`), resolved relative to `<stem>-data/assets/`. `assetFile` rejects absolute paths or `..` traversal.
- **Content-addressed naming (`storeBytes`):** SHA-256 of file bytes, truncated to the first 24 hex characters (`<sub_folder>/<sha256_24>.<ext>`). `assetKind(ext)` routes extensions: `svg` -> `svg/`, `png|jpg|jpeg|webp|gif|avif` -> `images/`, `mp4|webm|mov|m4v` -> `videos/`, `ttf|otf|woff|woff2` -> `fonts/`, others -> `files/`. Local `.jpeg` files normalize extension to `jpg` in `externalizeSrc`.
- **Other `src` forms:**
  - `data:` URLs (`image/png`, `image/jpeg`, `image/jpg`, `image/webp`, `image/gif`, `image/svg+xml`, `image/avif`) and local absolute / `file://` image paths: written out to `<stem>-data/assets/images/` on op arrival (`DocumentSession.transformOps` -> `externalizeOps`) and on file open (`DocumentFiles.openFile` -> `externalizeData`).
  - `http://` / `https://` URLs: kept unchanged in JSON (proxied via `archa-asset://remote/<encoded>` in Electron renderer).
- **Other `<stem>-data/` subfolders:** `chats/<threadId>.json` (`{ version: 1, threadId, agent, persona?, createdAt, updatedAt, messages }`), `chats/attachments/<threadId>/` (`asset:chats/...` resolves against `<stem>-data/`, not `assets/`), `skills/<name>/SKILL.md`, `memory/<slug>.md`, `reference/<stem>.json`.
- **Legacy `<name>-asset/` migration:** Pre-1.7.3 stored files in `<stem>-asset/` (or `ARCHA_HOME/runtime/assets/<docId>/`) with images directly at root and `chats/` / `reference/` beside them. On open and on save, `migrateDataDir` moves `DATA_SUBDIRS` (`assets`, `chats`, `skills`, `memory`, `reference`) to `<stem>-data/<entry>`, moves all other entries to `<stem>-data/assets/<entry>` without overwriting existing files (`force: false`), and removes the `-asset/` folder.

---

## 5. Other File Kinds Near Documents

- `<project>/.design/<name>.archa` and `<project>/.design/<name>-data/`: project designs (`packages/host/src/projects.ts`). Planned `.archadev/` files (`project.json`, `agents.json`, `plugins.json` in `docs/blueprint/FILE_FORMATS/02-archadev-project.md`): `not found in code`.
- `<stem>-data/reference/<fileKey>-p<N>.json` (and optional `.png`): PDF/image reference extraction cached by MCP `reference` tool (`packages/mcp/src/reference-tools.ts`).
- `<target>.archa.tmp`: transient atomic-write temp file during save (`packages/host/src/files.ts`).
- Export files written on user export (`packages/host/src/domains/export.ts`, `packages/formats/src/export/html.ts`): `.png`, `.jpg`, `.svg`, `.html` (+ `.css` and `<stem>-assets/`).
- Standalone `.json` document exports or document `thumbnail.png` files next to `.archa`: `not found in code`.

---

## 6. Gotchas for a Reader in Another Language (Rust)

1. **UTF-16 offsets in `text.spans`:** `start` and `end` are JS UTF-16 code unit indices over `text`, not UTF-8 byte offsets or Unicode scalar counts. Non-BMP characters (such as emoji) count as 2.
2. **Missing defaulted fields:** Zod `.default(...)` fills omitted properties on read; v1-v4 fixtures and minimal files omit defaulted keys (`rotation`, `opacity`, `visible`, `sizing`, `fills`, `textSizing`, etc.). `lineGap`, `textEffect`, and `nodeId` default to `null` and may be omitted or `null`.
3. **Number types and rounding:** JSON numbers may lack `.0` for integer-valued floats (`x`, `y`, `l`, `c`, `h`, `a`). `formatVersion`, `fontWeight`, `sides`, `wrap`, `spans[].start`/`end`, `open-files.active`, and `settings.autosave.seconds` are constrained as integers. Computed connector `points` and `x`/`y`/`width`/`height` are rounded to 2 decimals; oklch components to 4 decimals.
4. **Key ordering and whitespace:** `encodeArcha` sorts `pages/<id>.json` `nodes` keys with JS `.sort()` (UTF-16 code unit order) and writes 2-space LF JSON with trailing `\n`. Some fixtures (`packages/formats/test/fixtures/archa-v4/`) use 1-space indent or omit the trailing `\n`.
5. **Line endings:** `encodeArcha` writes `\n`; `text` nodes split paragraphs on `\n` (`packages/core/src/text.ts`).
6. **ZIP entries and compression:** Only `manifest.json`, `document.json`, and `pages/<id>.json` exist in practice (deflate level 6). Read page paths from `manifest.pages[].entry` rather than hardcoding `pages/${id}.json`. Do not require unbuilt blueprint entries (`assets/`, `components/`, `comments.json`, `thumbnail.png`).
7. **`manifest.json` vs `document.json` meta:** `decodeArcha` reads `id`, `name`, and `createdWith` from `manifest.json` and ignores `document.json`'s `meta` object. For `formatVersion == 1`, `v1ToV2` clears `variables` and `comments` to `[]`.
8. **Legacy `data:` URLs in v4:** `v4ToV5` is a no-op; a v4 `.archa` still holds `data:` URLs inside JSON until opened and re-saved by v5. Also check `<stem>-asset/` as a fallback if reading an unmigrated pre-1.7.3 folder read-only.
