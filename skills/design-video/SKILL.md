---
name: design-video
description: Create and refine animated 3D and 2.5D videos in ArchaDev Video Studio using pure time-driven three.js scenes (`renderAt(t, ctx)`), storyboard pacing, camera presets, live parameter sliders, and MP4/GIF export. Use whenever the user asks for an animated video, product reel, kinetic typography, logo sting, 2.5D parallax photo animation, or wants to edit/export a video project in Video AI beta.
---

# Designed AI videos (Video Studio beta)

A great short video is **clear motion choreography driven strictly by time `t`**, with disciplined
pacing, strong lighting contrast, and tweakable parameters exposed as live sliders. Write the
storyboard first, then build clean deterministic scenes.

## 0. Read first: non-negotiable technical rules

Every scene runs inside a sandboxed **three.js r188** previewer and frame-by-frame FFmpeg exporter.
Violating these rules breaks deterministic scrubbing or fails validation:

1. **Pure function of `t`.** Animate strictly inside `function renderAt(t, ctx)` where `t` is seconds
   inside the shot (`0` to `ctx.duration`). Never accumulate state (`+=`) across frames.
2. **No clocks, randomness, network, or imports.** Never use `Date.now`, `new Date`, `performance.now`,
   `Math.random`, `setTimeout`, `setInterval`, `requestAnimationFrame`, `fetch(`, `import(`, `eval(`,
   `new Function`, or browser storage/window escapes (`scene-rules.json` rejects them). Use
   `ctx.rand(n)` and `ctx.lib.noise(x, y, z)`.
3. **Create in `setup(ctx)`, mutate in `renderAt(t, ctx)`.** Build geometries, materials, lights,
   text, particles, and layers once inside `setup(ctx)`. Only update transforms, colors, uniforms, and
   `particles.update(t)` inside `renderAt`.
4. **Never move `ctx.camera`.** The studio drives `ctx.camera` from the shot's `camera` preset before
   every frame. Pick the right preset (`push-in`, `orbit`, `slow-drift`, etc.) instead.
5. **Read `ctx.params[key]` inside `renderAt`.** Never cache slider values in `setup`. Expose every
   value the person may want to tweak (colors, speed, intensity, glow, text size) in `params`.
6. **Adapt layout to `ctx.aspect`.** Both `9:16` and `16:9` must frame the subject cleanly (the
   camera keeps the 16:9 horizontal FOV, so width already fits; on tall frames scale the hero
   **up**, about 1.6–2×, never down) and keep 8% safe margins for `9:16`.
7. **World scale conventions.** Keep the subject about **2 units tall** centered around `[0, 0, 0]`;
   the camera starts at `[0, 0, 6]` (40° vertical FOV at 16:9).
8. **3D text via `ctx.lib.text3d`.** Do not attempt to load external fonts or `FontLoader` JSON.
9. **Always add lights.** Call `ctx.lib.lightRig(...)` in `setup(ctx)` or `MeshStandardMaterial` and
   `MeshPhysicalMaterial` will render black.
10. **Post-processing only via `ctx.post`.** Enable bloom and depth of field (`ctx.post.bloom`,
    `ctx.post.dof`) instead of creating custom render pipelines.

## Files in this skill

| File | What it is |
|---|---|
| [references/scene-contract.md](references/scene-contract.md) | Full `ctx` API with types, `ctx.lib`, `ctx.post`, forbidden tokens, and spec validation limits |
| [references/camera-presets.md](references/camera-presets.md) | All 10 camera presets, easings, parameter ranges, and pairing advice |
| [references/composition.md](references/composition.md) | Aspect-ratio adaptation, visual craft rules, color/pacing budgets, and the 2.5D parallax recipe |
| [references/storyboard.md](references/storyboard.md) | Shot pacing table (6–15 s beta sweet spot), storyboard template, and pre-create checklist |
| [examples/perfume-3d.video.json](examples/perfume-3d.video.json) | 9:16 two-shot luxury product spec (`push-in` + `orbit`) |
| [examples/perfume-3d.scene.js](examples/perfume-3d.scene.js) | Glass bottle from primitives, pedestal, bloom, sparkle particles, live params |
| [examples/parallax-25d.video.json](examples/parallax-25d.video.json) | 16:9 `slow-drift` spec expecting `bg`, `mid`, `fg` assets with `depth` |
| [examples/parallax-25d.scene.js](examples/parallax-25d.scene.js) | Multi-layer 2.5D parallax scene with subtle vignette and drifting dust |
| [examples/kinetic-text.video.json](examples/kinetic-text.video.json) | 1:1 kinetic typography reveal (`dolly-in`) |
| [examples/kinetic-text.scene.js](examples/kinetic-text.scene.js) | 3D text reveal via `ctx.lib.text3d` with smooth stagger and accent glow |

> **Note on example `.video.json` files:** each example spec uses `"codeFile"` to point at its
> companion `.scene.js` file. In a real `video_create` / `video_update` MCP call, **inline the JS
> source string** as the shot's `"code"` field instead of `"codeFile"`.

## MCP tools

When `id` is omitted, the tool targets the video currently open in Video Studio.

- **`video_create`**
  ```json
  {
    "name": "string",
    "prompt": "optional string",
    "aspect": "9:16" | "4:5" | "3:4" | "1:1" | "4:3" | "16:9" | "21:9" | "W:H",
    "resolution": 240..2160,
    "fps": 24 | 30 | 60,
    "style": "3d" | "2.5d",
    "shots": [
      {
        "id": "safe-id",
        "title": "string",
        "description": "optional string",
        "duration": 4.0,
        "camera": {
          "preset": "push-in",
          "speed": 1.0,
          "distance": 1.0,
          "easing": "cubic",
          "extra": {}
        },
        "params": [
          { "key": "accent", "label": "Accent", "value": "#e2b87b" },
          { "key": "spinSpeed", "label": "Spin speed", "value": 0.45, "min": 0, "max": 2, "step": 0.05 }
        ],
        "assets": [
          { "name": "bg", "file": "bg.png", "depth": 0.0 }
        ],
        "code": "<scene JS string>"
      }
    ]
  }
  ```
  Creates the project, returns `{ id }` and any validation issues. `fps` defaults to `30`. The studio
  opens and displays it immediately.

- **`video_update`**
  ```json
  {
    "id": "optional",
    "name": "optional",
    "aspect": "optional ratio, e.g. \"9:16\"; \"1080x1920\" also sets resolution",
    "resolution": 2160,
    "fps": 30,
    "style": "3d",
    "shots": [ /* patch semantics by shot id */ ],
    "removeShots": ["shot-id-to-delete"]
  }
  ```
  Shots with a new `id` are added; existing `id`s are patched field by field; `removeShots` deletes
  them. **`code` may be omitted** to keep the existing code of that shot (always prefer this for
  slider-level tweaks to `duration`, `camera`, or `params`).

- **`video_get { id? }`** — returns the full spec plus every shot's scene code. Always call before revising.
- **`video_list {}`** — lists all video projects.
- **`video_add_picture { id?, path }`** — copies a user photo (png/jpg/webp, ≤ 25 MB) into the
  asset library (`images/`) and returns `file` (a library path such as `images/photo.png`). Then `video_update` the shot with
  `assets: [{ name, file, depth }]`; the scene reads it via `ctx.lib.layer(name, z)`. Needed for 2.5D.
- **`video_export { id?, format: "mp4" | "gif", shortSide?, path? }`** — asks the open
  studio to render and encode via FFmpeg (`shortSide` defaults to the project's `resolution`). A progress toast appears
  for the person; returns the job info.

## Asset library

Everything lives under one tree, `<data dir>/assets/`: `images/ svg/ video/ audio/ models3d/ textures/ fonts/ scenes/ downloads/ misc/`
and `generated/{video,images,models3d}/` (exports and AI output). Each file is indexed (kind, origin, size, hash, size in pixels).

- **`asset_list { folder?, query?, kind?, origin?, sort? }`** — browse or search; returns entries with a library `path`.
- **`asset_add { path, folder?, name?, origin? }`** — copy a local file in (identical content is stored once). Use `origin: "ai-generated"` for files you made.
- **`asset_download { url, folder?, name? }`** — fetch a public http(s) file (≤ 50 MB) into `downloads/`. Private and local addresses are refused.
- Use the library `path` as the `file` of a shot asset. Exports land in `generated/video/` automatically.

## Format controls (ratio, resolution, fps)

The person sets these in the studio's **Format** panel; they live in the spec, so `video_get` shows them and
`video_update` changes them ("make it 9:16 4K" is `{ aspect: "9:16", resolution: 2160 }`).

- `aspect`: ratio presets 9:16 (Reels/TikTok), 4:5 (Feed), 3:4, 1:1, 4:3, 16:9 (YouTube), 21:9 (Cinematic), or any `W:H`.
- `resolution`: pixels of the **short side**, 240-2160. 480 / 720 / 1080 (default) / 1440 / 2160 (4K). 16:9 at 1080
  is 1920x1080 and 9:16 at 1080 is 1080x1920. Sizes are made even; the long side is capped at 4096 (21:9 at 4K
  is scaled down). 4K is slow and memory heavy; suggest 1080 unless asked.
- `fps`: 24, 30 or 60.
- Changing ratio or resolution never changes the scene code; only the render size changes. Re-check the layout
  with `ctx.aspect` when the ratio changes.

## Workflow

1. **Write the storyboard first in chat.** List every shot with its duration, camera preset, and
   visual intent (aim for 6–15 s total for beta). Wait only if the person asked to approve it;
   otherwise continue right away.
2. **Call `video_create`** with all shots, live `params`, and clean deterministic `code` strings.
3. **Check validation issues** in the tool result. If any appear, fix all of them in one
   `video_update` pass.
4. **Revise surgically.** For follow-up edits, call `video_get` first, then `video_update` changing
   only what was requested. Prefer tweaking `params`, `camera`, or `duration` over rewriting code.
5. **For 2.5D shots with user images**, ask or guide cutting the image into transparent layers using
   the existing image tools (`place_image`, `remove_background`, or the `design-transparent` skill),
   then register each layer in `assets` with normalized `depth` (`0` = far, `1` = near).
6. **Export when asked** using `video_export` (`mp4` or `gif`; it uses the project's `resolution`).
