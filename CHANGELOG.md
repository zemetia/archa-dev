# Changelog

All notable changes to this project are documented in this file, following [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

## [1.20.0] - 2026-12-19

### Agents
- **Faster agent turns (especially Antigravity):** skips redundant pre-build skill reads when a pre-loaded design guide covers the rules, accepts flexible `step`/`phase`/`steps` inputs without rejecting calls, strips host IDE hook env vars (`ORCA_*`) from design runs, enforces the non-research browser gate in the core for all agents, keeps Check to a single look at the auto-screenshot with any fix sent alongside `done`, and opens Antigravity turns with a standalone `say` line.
- **Immediate turn status:** the chat panel shows `Starting · <task size>…` with a live timer as soon as a turn begins, before the first model event arrives.
- **Better clipping & icon fallbacks:** `lint()` now catches floating `frame` layers clipped by a stage backdrop (even with `absolute: true`), `setProps` works on component mains, and `icon()` without a set prefix falls back cleanly to brand sets.
### App
- **Automatic updates.** ArchaDev checks GitHub Releases a short while after launch and every few hours, and downloads a new version in the background (only the changed parts). A card in the bottom-right corner shows "ArchaDev 1.10.0 available · Downloading 42%", then "Ready to install" with **Restart & update** or **Later**; Later installs it when you quit. You also get a system notification when it is ready. It never restarts on its own: every open window is checked first: unsaved documents are saved and running agents are waited for, with the windows named, a window that stops responding counts as blocked unless you choose Restart anyway (an update is also not installed on quit over unsaved work or a running agent). Settings → About shows the version, a **Check for updates** button with clear states and the release notes. Off in development builds; network and rate-limit errors stay quiet unless you press the button. Versions before this one do not update themselves, so install the first updating release by hand once.

### Development
- `pnpm dist` now writes `latest.yml` for the updater; `pnpm release:publish` uploads the installer, its `.blockmap` and `latest.yml` to the GitHub release.

### Model APIs (OpenRouter)
- **Settings → Model APIs**: add an OpenRouter API key (kept in the OS keychain — Windows Credential Manager, macOS Keychain or libsecret — never in a project, a settings file or a log), test it without spending credits, and choose a provider and model for each job: **LLM**, **Image generator** and **Decision AI**. The model lists come live from the provider, with prices. `OPENROUTER_API_KEY` works too when no key is saved.
- **Agents can generate images**: a new `generate_image` MCP tool draws a picture with the chosen image model (for example Gemini 2.5 Flash Image on OpenRouter) and puts it on the canvas as an image layer, or as a frame background with `fillOf`. It can follow up to four reference pictures, picks the aspect ratio from the box size, and replies like `execute` with a screenshot.
- **Open provider layer**: LLM, Image generator and Decision AI each have their own interface, registry and settings slot. Adding another aggregator is one adapter file plus one line in `builtinProviders()`; Settings, the RPC methods and the tools pick it up. Direct calls: RPC `ai.complete` and `ai.decide`. The Decision AI (a router / judge model) has its interface and slot ready; nothing in the app calls it yet.
- **Built-in skill `design-images`**: teaches agents (Claude Code, Antigravity, Codex) when to generate a picture and when to place a real photo, icon or SVG, how to write an image prompt from the design's palette, which aspect ratio to use, how to edit with reference pictures, how to place the result, to generate once, and what to do when no key is set. Antigravity can use its own generator and place the file; the website, social and slides skills point to it.
- **Transparent backgrounds (greenscreen)**: `generate_image` and `place_image` take `transparent: true` (plus `keyColor` green / magenta / blue / hex / auto, `keyTolerance`, `keyFeather`, `keyDespill`). The flat backdrop colour is keyed out with soft edges and despill before the picture lands on the canvas; when the edge is not a flat colour or the key leaves artefacts, the on-device Remove background model takes over. Antigravity's own generated files work through `place_image`. New right-click / Design panel action **Remove colour background** on image layers.
- **Built-in skill `design-transparent`**: teaches agents when a picture needs transparency, which key colour to use (green by default, magenta or blue when the subject has green), the prompt wording for a clean backdrop (flat `#00FF00`, no shadows, gradients or spill, subject inside the frame), the one-step removal, the model fallback and how to check the result.
- OpenRouter moved out of "More providers — coming soon" on the AI providers page.

### Fixed
- **Every window has its own browser.** An agent working in one window no longer opens the browser in another: each window (project) keeps its own tabs, and the agent's `browser` tool goes to the window that holds its document. The Browser panel in a window only shows and drives that window's tabs, and closing a window closes its tabs. Sign-ins are shared between windows and kept on disk (cookies, local storage, IndexedDB, cache), and are written out when a window closes or the app quits.

## [1.9.1] - 2026-12-05

### Slide editor and toolbars
- **Real-canvas slide editor**: Slide view now frames one slide at a time directly over the canvas (everything around it covered), so selecting, typing, moving, resizing, rotating, undo, live websites and agent edits work on the single document. A top bar adds Text, Image, Shape / Frame and Website elements and launches a full-screen **Present** slideshow; the bottom strip and the left Slides tab reorder slides by drag-and-drop and duplicate or delete on hover.
- **Contextual toolbars**: Selecting a layer shows a floating toolbar for its type — **Image** (replace, crop, flip, brightness/contrast/saturation/grayscale/blur adjustments, rounding, border, transparency, effects), **Shape / Frame** (fill, solid/dashed/dotted border, rounding, transparency, effects, auto-layout spacing), **Website** (URL bar, refresh, Interact toggle, Phone/Tablet/Desktop sizes, rounding, transparency, effects) and **Text** — each ending with layer order, lock, duplicate and delete.

### Agents and the web
- **Agents can read any website for real.** A new `capture` tool loads a page at desktop (1440) and mobile (390) width at the same time and saves everything an agent needs: the HTML after scripts ran, all CSS, fonts and pictures (downloaded), colours, fonts, type sizes and container width, the exact text of every section, and a screenshot of the whole page and of every section. It is kept with the design (`<name>-data/reference/web/`) and cached, so asking again is instant. Measured on axen.software: about 10 s for both widths, 20 ms from the cache.
- **Import a website as layers.** `import_capture` turns a captured page or one section into editable layers that match the original (boxes, borders, shadows, text with its own line breaks and colours, pictures, icons as vectors, canvas drawings as pictures). On axen.software a section differs from the screenshot by about 6% of pixels, mostly text anti-aliasing.
- **The browser is always there.** Before, the agent lost the browser on any message that did not contain the link, and the lead of a team only got a short summary from its researcher. Now every agent has the browser and capture on every turn, keeps the links of the conversation in mind, and researchers hand over the raw material instead of a summary.
- **A native browser for the agent**: each agent session has its own tab that stays between messages; besides click, type, scroll, hover and screenshots it reads the page's source (`source`: rendered HTML, the server's HTML, CSS, scripts, network requests). Scrolling and clicking keep working when the window is behind other windows.
- **You see what the agent saw**: screenshots from the browser and from captures show under their step in the chat.
- When a site is named, the agent captures it before designing, uses its text word for word and checks the result with `compare` against the section screenshot.

### Export
- **Export follows slide order**: Multi-page PDF and Website exports now order pages by the slide list (drag-and-drop order in Slides) instead of canvas position, and keep image crop, flip, adjustments and dashed/dotted borders (SVG omits crop).
- **Export → Website**: frames become a static website: `index.html` (and a page per other frame), one `styles.css`, pictures shrunk to the size they show at (opaque photos as JPEG), Google fonts saved locally, and a `.zip` next to the folder. Frames that differ only by a size word (`Home` and `Home Mobile`) become one responsive page that switches layout by screen width. Shapes that are not HTML export as SVG. Runs in the background with a progress card and a system notification; **Preview** opens a quick build in your browser.

## [1.9.0] - 2026-12-03

### Export
- **Much smaller, faster PDFs.** A 6-page website export went from 110.7 MB to about 6 MB (Standard). Pictures are cropped to what shows and resized to the quality you pick, photos become JPEG and transparent art PNG, a picture used on many pages is stored once, and only blur or shadow areas are turned into images. Text stays real, selectable text and vectors stay vectors.
- **Quality slider** with four stops, Draft (72 dpi), Standard (150 dpi, default), High (220 dpi) and Print (300 dpi), each with a one-line description and a live size estimate. **Advanced** sets dpi, JPEG quality, image format, effect resolution, colour or grayscale, pages and metadata; changing it shows Custom.
- **Export lives at the bottom of the Design panel** and opens for whatever is selected: frames, or any layer as PNG, JPG, SVG or PDF. It is gone when nothing is selected. File → Export… (Ctrl+Shift+E) opens it for the whole document as PDF.
- **Exports run in the background**, two at a time with the rest queued, so you can keep designing. Each one has a card in the bottom-right corner with page progress, cancel, and Open / Show in folder when done (Retry if it fails), plus a system notification when it finishes.
- The format menu is a themed dropdown with a short hint per format, instead of the system list.

### Agents
- **The chat shows the agent's thinking.** Claude's own (summarised) reasoning streams under "Thinking…" while it works and folds into one line, "Thought for 6s", that opens again on click. Codex reasoning shows the same way. Nothing is invented: a step whose thinking the model does not share shows only its duration. Settings → General → **Show thinking** hides it. Thinking is kept with the conversation, never in the design file.
- **Step timeline**: every action is a compact row with its icon, a one-line reason from the agent, running / failed status and duration, grouped under the phase it belongs to (Understand, Plan, Build, Check, Report). Code and results stay folded.
- **Plan card**: for a new section or page the agent sets 3-6 steps first; they tick off as it builds.
- **Thinks in phases**: understand the canvas, plan the structure (grid, spacing and type scales, colour roles, reuse), build in batches, one checklist-based check, then a reply with the 2-4 key design decisions and why.
- **Scales to the request**: small edits think less and skip the plan; sections and pages plan first. The plan is sent together with the first build step, not as a separate turn. The check looks only for concrete layout faults; small edits skip it, and sections and pages get at most one fix round, after which the agent reports what is left instead of looping.
- **No research unless you ask**: the agent does not browse the web while understanding the request; web and browser tools open only when you ask for research or point to a site.
- The chat stops following new output while you scroll up to read.

## [1.8.0] - 2026-11-28

### Projects and files
- **Open this folder with Archa**: right-click a folder (or inside one, or a drive) in Explorer. Also File → Open folder… (Ctrl+Shift+O). The folder becomes a project in its own window; an open project is focused instead of opened twice.
- **`.design/` folder**: every project gets `<folder>/.design/` for any number of `.archa` files. New designs save there without asking for a path (`Untitled.archa`, `Untitled 2.archa` …). The project chip in the title bar lists them.
- **Reopens what you had open** (like VS Code): each window — a project or the public window with no folder — remembers its open files in ArchaDev's own folder and opens them again next time. Unsaved untitled work outside a project comes back too.
- **Auto-save**: open designs with changes are saved when an agent finishes and every 45 seconds. Settings → General turns it off or changes the interval. Quitting never loses unsaved work.

### Agents
- **`archa mcp --headless` (`-hl`)**: agents can design without the app open. With no app running it starts ArchaDev's core inside the CLI, which opens and saves `.archa` files. Plain `archa mcp` still needs the app.
- Agent tools accept what they did before the rewrite: `save_document` without `doc`, `say` with an empty `nodeId`, long document names.
- Pictures placed from a download keep their file name on Windows and macOS / Linux alike.

### Look
- New **Frost Indigo** logo mark.

### Under the hood
- The core host is now its own package (`@archa/host`), shared by the app and headless `archa mcp`. Every RPC method and agent tool is defined once in a registry, and every request is checked against it before it runs.
- Lint (Biome) and CI (typecheck, lint, tests, docs check on Windows and Linux) on every push.

## [1.7.3] - 2026-11-26

### Canvas
- **Alt while resizing scales the contents too**: children, fonts, strokes, radii, gap, padding and shadows follow the box, like the Scale tool (K). **Alt+Shift** also keeps the ratio. Works for one layer and for a multi-selection (Alt no longer means "from the centre" there; rotate still uses Alt for the box-centre pivot).
- **Smart guides while moving** (Canva / Figma style): a dragged layer snaps its left / centre / right and top / middle / bottom to nearby layers and to its frame, with red guide lines. Hold Ctrl / Cmd to move freely.

### Chat
- **Agent logos**: the agent picker and every agent cursor on the canvas show the Claude, Antigravity or Codex logo.
- **How long the agent worked**: each turn ends with "Worked for 1m 05s" (plus cost when known) under the reply; a live timer ticks while it runs. Stopped and failed turns say "Stopped after …" / "Failed after …".
- **Send now for queued messages**: a message sent while the agent works is pinned above the composer instead of landing in the chat early. **Send** stops the current turn and runs it next; **X** drops it. It joins the history when its turn starts.

### Browser
- The page no longer gets stuck in the wrong place when the Design or Layers panel opens or closes (it used to need a resize to catch up).
- The browser pane opens at its minimum width (360 px) and can only be dragged wider.

### Data folder
- **`<name>-asset/` is now `<name>-data/`**, one folder for everything that belongs to a design but not inside the `.archa`: `assets/` (by type: `images/`, `svg/`, `videos/`, `fonts/`), `chats/`, `skills/`, `memory/` and `reference/`. Older folders move into the new layout the first time the file is opened; image references keep working.

### Agent memory
- **Agents remember between chats.** Global facts (your taste, standing rules) live in `~/.archadev/memory/`; facts for one design live in its `<name>-data/memory/`. The newest ones come with the first message of every chat, for every agent.
- New MCP tools `remember`, `forget` and `recall`: an agent saves a fact when you correct it or say how you always want something.
- **Settings → Memory** lists both scopes, adds a fact by hand and forgets one.

### Skills
- **Document skills**: skill folders in `<name>-data/skills/` are on for that design's chats and win over a same-named library or built-in skill. Settings → Skills lists them under "This document".
- **`read_skill` for every agent**: a new MCP tool returns a skill's `SKILL.md` with the list of its files, or one of those files (references, examples). Codex and Antigravity now actually use skills on their own, and every agent — Claude included — can open a skill's reference files, without file access.

### Agents
- The rebuild guide keeps reference work moving: one `reference` call per page, no screenshots before anything is built, one PDF page at a time, at most 3 `compare` rounds per section — so an agent no longer loops over the same reference.

## [1.7.0] - 2026-11-24

### Layers
- **Layer order matches the canvas**: the top of the Layers list is the top-most layer; auto-layout frames list children in flow order.
- **Drag & drop in Layers**: reorder siblings, drop into another frame, or drop out to the parent / page root. Canvas position is kept, self/descendant drops are refused, and each move is one undo step.

### Groups
- **Group / Ungroup** (Ctrl+G / Ctrl+Shift+G, canvas and Layers right-click, agent `group()` / `ungroup()`): works across parents, keeps page position, rotation and z-order, takes the flow slot in auto layout, and handles nested and multiple groups in one step. Ungroup folds the group's rotation, opacity, hidden and locked state into its children. Group bounds refit to their children on every commit. Click selects the group, double-click enters it.

### Canvas
- **Multi-selection transforms as one unit**: one shared box for the whole selection. Scaling moves and resizes every layer together so the arrangement keeps its shape (Shift ratio, Alt from centre); the Scale tool (K) also scales fonts, strokes and radii. Rotating turns every layer around the mean of their centres (Alt: box centre, Shift: 15° steps). Live size / angle readout; one undo step per gesture.

### Slides
- **Slide view**: a Canva-style vertical, scrollable view of every slide from the Slides tab, with a **+** between and after slides that adds a new frame from presets (16:9, 4:3, 5:4, A4, Letter, square, 4:5, story) or a custom size. Each slide's size can be changed from its row.

### App
- **App menu on the ArchaDev logo**: File, Edit, View, Import, Export selection, Settings and Help, with shortcuts; items without a backend are disabled with the reason.

### Agents
- **Gemini / Antigravity delegation**: our MCP tools are listed in Gemini's schema subset, and when agy fails with `function_declarations[N]...items: missing field` the error now names the MCP server and tool that caused it and how to disable it.

## [1.6.0] - 2026-11-23

### Design fidelity
- **Gradients and picture fills**: fills are now a stack of solid, linear gradient (CSS angles), radial gradient and image paints (crop / fit / stretch / tile), on any shape or text. Photo scrims are a real gradient instead of stacked translucent rectangles. `place_image { fillOf }` puts a downloaded photo into a frame's fills. The Fill panel switches between Solid / Linear / Radial / Image with editable stops.
- **Rich text**: `spans` style ranges of one text node (colour, font, weight, italic, size, tracking, underline) — a two-tone headline is one layer. Spans follow edits to the text.
- **Tokens bound to layers**: write `"$color/accent"` (or `bind()`) and the property follows the variable; changing the token restyles every bound layer in one undoable step. HTML export prints them as CSS variables.
- **Components v2**: edits made on an instance survive a sync; components get text / boolean props and variant sets (`setProps(button, { label: "Buy", size: "lg" })`); Reset drops an instance's own changes.
- **Built-in fonts**: Inter, Inter Tight, Geist, Geist Mono, DM Sans, Manrope, Plus Jakarta Sans, Space Grotesk, Outfit, Sora, Instrument Sans/Serif, Bricolage Grotesque, Fraunces, Playfair Display and JetBrains Mono ship with the app and draw the same on every machine.
- **Grids**: frames take `wrap` (items per line) — 6 cards in a 3-column frame become two rows by themselves, like CSS `grid-template-columns: repeat(3, 1fr)`; `lineGap` sets the space between rows. Agents can write `columns: 3`, `gridTemplateColumns` or `rowGap`. Exports as CSS grid; the Auto layout panel has a Cols/Rows field.
- **Glass that agents actually use**: frosted-glass (background blur) is now in the agents' core guide with a recipe, takes CSS-like shorthands (`backdropBlur: 16`, `backdropFilter: "blur(16px)"`), and a lint warns when the glass fill is opaque.
- `.archa` format 4 (older files open unchanged).

### Files
- **Images live next to the file, not inside it.** Saving `landing.archa` keeps its images in `landing-asset/images/` and the document only points at them (`asset:images/…`). Pasted, imported and agent-made images are written there as they arrive, so `.archa` files no longer carry base64 and stay small.
- Opening an older file moves its embedded images out into the folder; save once to slim the file down. File format is now version 5 (older ArchaDev versions cannot open it).
- Agents can place a photo by its file path or URL instead of sending the image itself.
- Exports (HTML, SVG, PDF) and published library components still include their images.

### Chat
- **Every conversation is its own `.json` file** in `<name>-asset/chats/`, with its pasted images in `chats/attachments/`. Conversations travel with the design folder and load from there when you open it; they are never stored inside the `.archa`. History from earlier versions moves over on first open.


### Agents
- MCP tools (`get_state`, `execute`, `screenshot`, `export_svg`, `say`) take a `doc` argument — a document id, `.archa` path or name — so an agent can work on any open document, not only the active one. New tools: `list_documents`, `open_document`, `new_document`, `save_document`.
- Screenshots are no longer shrunk: agents get the full-size image plus a temporary file path. A tall page comes back as readable full-width slices, each labelled with its y range. Replies stay under the size MCP clients accept, so a long page no longer drops the connection. The in-app browser screenshots work the same way.
- **Rebuild from a reference.** `reference` reads a PDF page (or image) into numbers — every text line with position, size and colour, boxes with their corner radius, the palette, the type scale — and puts its photos straight into the document's asset folder. `compare` diffs a build against the reference and names the layers in the worst regions, with a heat map. A built-in `rebuild` guide walks agents through it.
- `execute` gains `image(path)`: the app reads the file, copies it into the asset folder and uses its real size.

### Canvas
- **Text fits its box.** Layout measures text with the real widths of the built-in fonts instead of an estimate, and the canvas draws with the same metrics, so hug-sized frames, centred text and wrapped paragraphs line up.
- Outside strokes no longer erase the fill of the shape they belong to.
- Fixed icons whose shapes are made of several paths (arrows, search, x and many more across lucide, Tabler, Phosphor and Heroicons) drawing broken lines.

### Settings
- Claude Code installed through npm signs in again (it failed with `spawn … ENOENT` on Windows).

## [1.5.0] - 2026-11-21

### Pictures from the web
- **Agents research and fetch images inside ArchaDev**, no Python: the browser tool can `search` Google (web or Images), list the `images` on a page, and `download` one (by URL, from the page, or as a screenshot of an element) — the agent sees a preview to choose from.
- **`place_image`** puts a real photo or logo straight on the canvas; the file is also saved under `~/.archadev/downloads`.

### Rotation
- **Any layer can be rotated**, text included: drag the round knob above the selection (Shift snaps to 15°) or type the angle in the ↻ field. Resizing a rotated layer keeps its opposite corner in place; exports keep the rotation.

### Text like Canva
- The Text tool makes a text box with a set width: long text wraps instead of widening it, also when you edit existing text.
- Drag a **corner** to scale the text with its box; drag a **side** to change the width. Text no longer has top/bottom handles.
- **Text toolbar** over the canvas: font, size − / +, colour, **B** / *I* / U / S, aA case, alignment, bullet / numbered lists, letter and line spacing, transparency.
- **Effects panel**: Drop, Glow, Echo, Outline, Background, Splice, Hollow, Neon, Glitch — each with its own sliders and colour — and **Curve** to bend text into an arc.

### Agents
- **`done`** tool: an agent calls it when it finishes, and its cursor leaves the canvas instead of idling.

## [1.4.2] - 2026-11-21

### Social posts
- **Instagram content looks like posts, not web pages.** A new built-in guide `social` rides along automatically when a request mentions Instagram, feed, carousel, reels, 4:5 or 9:16: 1080×1350 frames, headlines of 96–130px, nothing under 26px, one hero at extreme scale, one overlap, no badges or card grids.
- The **design-social** skill now builds on the canvas first, with a checked example (`examples/canvas-post.js`).
- **Finding skills**: `/` in the chat also searches skill descriptions — `/instagram`, `/feed` or `/carousel` find **design-social** — and shows up to 12 in a scrolling list.
- **Fewer false warnings**: text contrast is measured against the shape behind it (a sticker, a card), and a crop at the edge can be marked as intended with `absolute: true`.

## [1.4.1] - 2026-11-21

### Brand
- **New ArchaDev logo** (gold "A"): in the title bar, the chat welcome, and as the app, installer and taskbar icon.

## [1.4.0] - 2026-11-21

### SVG
- **AI-written SVG lands on the canvas as a drawing.** Agents get a `place_svg` tool and an `svg(markup, parent, opts)` helper in `execute`: shapes become editable vector layers; SVG with gradients, text, filters or masks is placed as an exact image (the agent is told which). SVG markup put into a text layer is placed as a drawing instead of showing the code.
- **SVG in chat replies shows as a picture** with **Place on canvas**, Copy and the source — for ```svg blocks, bare `<svg>` markup and every `place_svg` step.
- **One SVG parser everywhere** (file import, drag and drop, paste, My icons, chat, agents), now without the DOM: rotated and skewed shapes, arcs and `<style>` class rules stay vectors. Pasting SVG with gradients or text no longer does nothing — it lands as an image.
- New built-in design guide `svg` and skill **design-svg** (logo marks, spot illustrations, charts, patterns).

## [1.3.0] - 2026-11-20

### Text
- **Clean in-place editing**: the old text no longer shows doubled under the editor, and one edit makes one undo step.
- **Enter saves**, Shift+Enter starts a new line.
- **Font picker**: search every font installed on this computer, each previewed in its own face, with keyboard navigation; type a name that isn't installed to use it anyway.

### Canvas
- **Drag and drop photos** from Explorer (or a browser) onto the canvas: they land under the pointer, inside the frame there, side by side when you drop several. Dropping a photo on the chat composer attaches it to your message.
- **Remove background**: right-click an image (or Design panel → Image) to cut the subject out, on this computer. The model (BiRefNet lite, MIT) downloads once (~224 MB); the photo never leaves your machine. Undo brings the original back.
- **Drag layers out of frames**: a photo or any layer can now be dragged out of an auto-layout frame (dragging inside it still reorders) and stays visible while it leaves a clipping frame. Dropping into an auto-layout frame shows where it will land.

### Export
- **Multi-page PDF**: select several frames (Shift+click or drag a box) and export them as one PDF, a page each at its own size, in canvas order (left to right, top to bottom). From the Design panel's Export section or right-click **Export as PDF**. PNG, JPG and SVG with several layers save one file per layer into a folder.

### Chat
- **Expandable steps**: every step the agent takes (execute, inspect, screenshot…) opens to show what it did: the code it ran or the arguments, and what came back (or the error).
- **Built-in design skills are on**: `design-website`, `design-pdf`, `design-slides`, `design-social` and `design-flows` now ship with the app and reach every chat run (Claude Code loads them as skills; Antigravity and Codex get them as a list to read). Turn one off in Settings → Skills; a library skill with the same name replaces it.
- **`/skill` mentions**: type `/` in the composer to pick a skill or a built-in guide; its instructions go with that message, for every agent.
- **Minimal by default**: agents now build only what you ask for, without filler sections, labels above headings, badges or extra copy, unless you ask for more.

### Design skills
- **Design taste rules** in every design skill: no labels above headings, one hero at real scale, layered depth with overlap, a repeated motif and a decoration budget, plus a self-check.
- New examples: an annual report, a CV and a studio profile (PDF), a launch deck and a research deck (slides), and a new `design-social` skill with Instagram posts and a carousel.

## [1.2.0] - 2026-11-20

### Assets: icons and logos
- **Assets panel** (grid button on the tool rail, or Shift+I): over 20,000 icons in one place. Lucide, Tabler (outline + filled), Phosphor (thin, light, regular, bold, fill), Heroicons (outline, solid, mini, micro) and about 3,500 brand logos in their brand colours. Search one set or all of them, pick a size and colour, then click to insert or drag onto the canvas.
- **My icons**: upload your own SVG or PNG icons and logos. They are saved on this computer for every document; SVGs stay editable vectors.
- Agents reach every set too: `icon("tabler:home")`, `icon("ph-fill:heart")`, `icon("logos:github")`, `icon("my:<name>")`, and `icons("query")` searches them all.

### Fixes
- The tool rail and the right-click menu scroll instead of running off a short window.

## [1.1.0] - 2026-11-20

### Design skills
- **Four design skills for agents** in `skills/`: `design-website` (minimalist professional sites), `design-pdf` (designed PDF documents), `design-slides` (decks as editable PPTX or HTML/PDF) and `design-flows` (page maps, user flows, swimlanes, state diagrams). Import them in Settings → Skills.
- Each skill ships a complete worked example, ArchaDev canvas snippets for `execute`, a reference of which ArchaDev tools to call (and the `execute` traps seen in real runs), and render scripts that use the installed Chrome/Edge: page screenshots at phone/tablet/desktop width, HTML → PDF with page previews, PPTX previews through PowerPoint, and Mermaid → SVG/PNG.
- Every canvas snippet was run through the real executor, and every example was rendered and checked.

### Web page objects
- New web pages start as a phone (390 × 844) and empty; the link is asked once, then never shown.
- The toolbar snaps to Phone / Tablet / Desktop and saves JPG screenshots: Wide (1440 × 900) or Object (as shown).
- Page scrollbars are hidden; a wheel over the selected page scrolls it without double-clicking. The placeholder card drops the address strip.

## [1.0.1] - 2026-11-20

### Design panel
- **Rebuilt right sidebar.** Layer name with type icon, then Create component, Context, Alignment, Position, Auto layout, Dimensions, Appearance, Text, Fill, Stroke, Effects, Code and Export.
- **Alignment works everywhere.** One layer aligns inside its frame; several align to their bounds; distribute evens out 3+ layers. A layer inside auto layout now changes the parent's alignment instead of doing nothing, and a lone top-level layer says why it can't be aligned.
- **Auto layout:** pick freeform / vertical / horizontal, place children with a 9-dot grid, gap with Space between / Space around, padding per axis or per side.
- **Dimensions:** Fill width/height and Hug width/height checkboxes; typing a width or height makes that side fixed again (text switches to wrapping).
- **Context:** a note for agents on any layer ("keep the price on one line"). Agents see it in their state and in `inspect`.
- **Effects:** drop shadow, inner shadow, layer blur and background blur (frosted glass). Shadows now keep their size at every zoom.
- **Fill opacity** can be typed again (the % field was read-only). **Code:** copy HTML + Tailwind or HTML + CSS to the clipboard, or export it.
- `.archa` format 3 (new effect types, `space-around`); format 2 files open unchanged.

### Agents
- New `inspect` tool and `outline()` helper: a compact read of a design (sizes, layout, paints, text, context) instead of large `get()` JSON.
- `align()`, `distribute()` and `wrap()` in `execute` use the same code as the design panel, so agents arrange layers in one call instead of computing x/y.
- More CSS / Figma spellings are understood (`alignItems`, `justifyContent`, `flexDirection`, `borderRadius`, `stroke`, `blur` / `inset` / `backdrop` effects).
- `get_state` includes an outline of the selected layers and every context note.

### Canvas
- **Connectors** (tool L) for workflows, flowcharts and page maps: drag from one layer to another; the line sticks to both and follows when they move. Elbow (90°) or straight, rounded corners, arrow / dot / no caps; drag an end handle onto another layer to reattach. Exported to SVG and HTML; agents create them with `insert(null, { type: "connector", start, end })`.
- **Right-click menu**: paste here, copy, duplicate, bring to front / send to back, group (Ctrl+G), frame, ungroup (Ctrl+Shift+G), add / remove auto layout, create component, delete, and a pixel grid toggle.
- Chat messages can be selected and copied.

### Orchestrate mode
- **Orchestrate** in the chat composer turns the agent you talk to into a team lead. It splits the job and sends other agents to research or build different sections of the same page at the same time, then checks and joins their work. Each worker has its own name, colour and cursor on the canvas, and can be Claude Code, Antigravity or Codex.
- **Team view** (the Team button in the chat header) fills the window with the team as connected circles: which AI each agent is, its task and the prompt the lead gave it, live status and latest step. Hover shows the whole prompt; clicking an agent zooms into it and opens its chat. Back or Esc returns to the canvas.
- When the whole team is done, the lead is told on its own and checks the result. Stopping the lead stops its team. Worker chats open from the team view and have a back arrow to the lead; History lists only the lead.

## [0.4.0] - 2026-11-19

### Settings
- Adding a Claude or Codex account no longer asks for a name or e-mail. The account is named after the login you sign in with, and for Claude, Add account opens the sign-in straight away.
- The "Use an existing config folder" option is gone; ArchaDev keeps each account in its own folder. Accounts linked to a folder earlier keep working.

### Chat agent: faster and better results
- **Warm sessions.** Claude and Antigravity now keep one process per conversation, so follow-ups skip the start-up. The process starts as soon as you click into the composer.
- **Queue and Send now.** While an agent works, Enter queues your next message; Ctrl+Enter (or the lightning button) stops the current turn and sends it right away. Stop keeps the session alive.
- **Selection chip.** What you have selected is attached to the message as its focus (remove it with ×).
- **Built-in design guides** (landing, web app, mobile, layout, taste, type and colour, components, icons). The matching guide is sent with the first message; agents can read others with `read_guide`.
- **Leaner Claude runs.** Design runs use ArchaDev's own system prompt and no coding tools: about a tenth of the context per step.
- **Agent helpers:** `icon()` places any lucide icon as a vector; text without a colour is fixed automatically; every building step returns a screenshot without an extra call. Each turn ends with its time and cost.
- Agents get fewer failed steps: common CSS/Figma spellings (`auto`, `stretch`, `vertical`, `bold`, `content`…) are understood, names can be re-declared between calls, and errors quote the value that was wrong.
- Dev runs with their own `ARCHA_HOME` use their own core pipe, so they no longer collide with the installed app.

### Export
- The Export section of the Design panel now offers **PNG, JPG, SVG, PDF, HTML + CSS and HTML + Tailwind** for any selected layer, with 1x–4x scale for PNG and JPG. The last choice is remembered.
- **HTML + CSS** writes the page, a CSS file with one class per layer, and an assets folder for images. **HTML + Tailwind** writes one page styled with Tailwind classes. Auto-layout becomes flexbox; hug, fill and fixed sizes carry over.
- **PDF** is one vector page at the layer's size, with selectable text.

## [0.3.0] - 2026-11-19

### Tool rail
- The left tool rail is reorganised. A chevron under a button opens its family:
  - **Move / Scale / Hand.** Scale resizes a selection together with everything inside it: text, strokes, corner radius, gaps, padding and shadows.
  - **Rectangle, Ellipse, Polygon, Icon, Import image or SVG.** Script and Import Figma are marked coming soon.
- New tools: **Pen** (curves, closing, Enter to finish), **Sticky note**, **Web page** (a live site on the canvas that you can scroll and click after a double-click), and **Comment**.
- **Variables** opens a table of the document's colours, numbers and text values. Agents see them in their state and can set them.
- **Find layer** (Ctrl+F) searches layer names, text and URLs, then selects and zooms to the result.
- **Icon** inserts any lucide icon as an editable vector. **Import image or SVG** (Ctrl+Shift+K): an SVG becomes editable vectors when it can.
- **Comments**: drop pins, reply, resolve, and **Apply** (or Apply all) to have the chat agent make the change. Applied comments resolve when the agent finishes.

### Documents
- `.archa` format 2: polygon, vector path, image, sticky note and web page nodes, plus document variables and comments. Older files open and upgrade automatically.
### Agent sessions
- Every chat works under its own random name (for example "Swift Heron") instead of "claude" or "agy". The name stays with the conversation and shows in the chat header, the History list, the activity feed and undo history.
- Chats on the same document run in parallel: start a New chat while another is working and both design on the canvas at once. Only a second message to a conversation that is still working is refused.
- Each agent session has a live cursor on the canvas. It follows the agent's work step by step (creating, editing, copying, moving, deleting, reading, checking), outlines the node it is on, shows "<name> · <action> <node>", and leaves a dashed path behind. Each session has its own colour.
- Agents can copy any part of the design with the new `copy()` in `execute`.

## [0.2.4] - 2026-11-19

### Settings
- Settings is now one dialog with grouped pages: AI providers, Skills, MCP servers, Connect an agent, GitHub, Integrations and About.
- AI providers shows Claude Code, Antigravity and Codex on one page with their real logos; Gemini CLI, Ollama and OpenRouter are listed as coming soon.
- Skills: write a skill, import a skill folder, or copy one from Claude Code, Codex, Antigravity or `~/.agents`. Skills that are turned on reach chat runs.
- MCP servers: add external servers (command, HTTP or SSE), test them and see their tools, import the ones Claude Code, Antigravity or Cursor already use, or start from a preset. Servers that are turned on reach chat runs. Secret values stay on this computer and are never shown again.
- Connect an agent: copy-paste commands that register ArchaDev's MCP server with Claude Code, Codex, Antigravity or any MCP client.
- GitHub and other integrations are shown as coming soon.

## [0.2.3] - 2026-11-19

### Chat
- Antigravity gets the ArchaDev tool list and `execute` guide in its prompt, so it designs right away instead of searching files first. In testing, a small card went from about 6 minutes (or repeated failed attempts) to about 1.5 minutes with one `execute`.
- A rolled-back `execute` now shows in the chat as "execute failed · <reason>", so you can see why the agent retries.
- Agent progress notes (`say`) and screenshots show once, not twice. Agent replies render Markdown (bold, code, lists, headings).
- Claude Code sign-in failures show once, with how to sign in. Validation errors are readable sentences instead of raw JSON.
- If you stop a run before the agent answers, your request is passed on with your next message in that chat, so "continue" keeps working on what you asked.
- A run started from another window or from the CLI opens its conversation in the chat panel. The "1 live" badge stays on one line, and the Stop button is visible.
- `execute`: reusing a `const` name from an earlier call now explains how to fix it.

## [0.2.2] - 2026-11-19

### Left menu
- One header row: Chat on the left, and Layers, Components, Slides and Library aligned right. History opens from the chat header.
- **History**: conversations are saved per document and survive restarts. Opening one resumes that agent session, and New chat starts fresh. Old conversations can be deleted.
- **Components**: turn a frame into a reusable component with a short description, insert linked instances, sync every instance after editing the main, or detach one. Layers marks components and instances in violet.
- **Slides**: every top-level frame shown as a picture at its own size and ratio. Click one to jump to it.
- **Library**: publish components to a global library (`~/.archadev/libraries`) and use them in any document. The first insert adds a local main, and later inserts are instances of it.

### Agents
- Agents get the component and library lists in their canvas state, plus new `execute` helpers: `components()`, `makeComponent()`, `instance()`, `syncInstances()` and `fromLibrary()`. The designer prompt tells them to reuse components before building new ones, so designs stay consistent.

### Chat
- Antigravity and Codex join Claude Code in the agent picker. Agents that are not installed show as "Not installed".
- The model list comes from the installed CLI: Claude Code aliases plus your account's extra models, `agy models` for Antigravity, and Codex's model cache. Your agent and model choice is remembered.
- Agent, model and account pickers are themed dropdowns instead of the system ones.
- Replies stream into the chat while the agent writes, and every run ends with a reply, an error, or "Finished without a reply".
- Fixed: a Claude Code run waited ~3 s for input before starting, and your own Claude Code hooks and plugins were loaded into design runs. Long prompts now go through stdin, so they no longer hit the Windows command-line limit.

## [0.2.1] - 2026-11-18

### Shell
- Left and right sidebars collapse and expand: Ctrl+\ (left), Ctrl+Shift+\ (right), the toggle at the top of the tool rail (left), or the button in the right panel header. When the right panel is hidden, a floating "Design" button brings it back. Panel state is remembered between sessions.
- Left panel tabs are compact icon tabs; the active one is highlighted in the ArchaDev violet and its name shows as the section title.
- Right panel has a header showing the selection name (or "Design") and a violet accent mark.

### Chat
- The composer is now its own card under the thread. It shows the target document, a colour dot for the selected agent, and a violet send button.
- New empty state: suggestion chips fill the composer (they never send on their own), plus short notes on self-checking agents, connecting a terminal agent over MCP, and local `.archa` saves.

## [0.1.0] - 2026-11-18

First release of ArchaDev, a design canvas built for AI agents first.

### Canvas
- Frames, rectangles, ellipses and text on an infinite canvas with pan and zoom.
- Select, marquee, move, resize, drop a layer into a frame, and reorder inside auto-layout.
- Auto-layout (row or column) with gap, padding, align, justify, and fixed/hug/fill sizing.
- Inline text editing, per-author undo/redo, copy/paste/duplicate, wrap in frame or auto-layout.

### Panels
- Layers panel with rename, hide and lock.
- Design panel for position, size, auto layout, appearance, fill, stroke, shadow, text, align and export.

### Files
- `.archa` documents (zip of JSON) with several open in tabs, Save / Open, and `.archa` file association.
- PNG (@2x) and SVG export.

### Agents
- `archa mcp`: MCP server for local agents, which edits the open canvas live. Tools: `get_state`, `execute`, `screenshot`, `export_svg`, `say`.
- `execute` runs the agent's JavaScript in a QuickJS sandbox as one transaction. On failure everything is rolled back and the agent gets an `editId` to patch the snippet.
- Each reply lists lint issues, and screenshots of unchanged frames are not sent again.
- Chat panel: runs Claude Code headless on the open document and shows its progress, with agent edits outlined on the canvas.
- Settings → Agents (Ctrl+,): several login profiles each for Claude Code, Antigravity and Codex, with a per-run account picker in Chat. Tokens stay on this computer and never cross the app protocol.

### Cache
- Frame bitmap cache keyed by content hash, so panning and unrelated edits don't repaint frames.

### Known limitations
- Windows installer only, unsigned (SmartScreen shows a warning).
- `archa mcp` needs the app to be open (no headless mode yet).
- No `.archadev` project mode, components, variables, plugins or `.pen` import yet. See `docs/plan/ROADMAP.md`.
