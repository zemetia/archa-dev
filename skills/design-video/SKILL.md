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

- **`video_get { id? }`** — returns the full spec plus every shot's scene code and a `timeline` digest (tracks, clips, ids). Always call before revising.
- **`video_timeline { id?, ops }`** and **`video_catalogue {}`** — see *Timeline* below.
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

## Timeline: assemble and edit clips (`video_timeline`)

A video is **shots** (scene code, what `video_create` / `video_update` write) played by **clips** on **tracks** (the timeline the
person sees under the preview). Every shot gets a scene clip on the scene track automatically (new shots go to the end). Everything
else is a clip you add: **image** (photo or SVG), **video** (an imported file, with its own sound), **text** (a title drawn over the picture),
**audio** (music, voice-over, effects). Tracks are stacked bottom first (track 0 is the back layer); clips on one track never overlap;
an audio clip lives on an audio-only track.

Read the timeline with **`video_get`** (`timeline` lists tracks, clips with ids, start/end, asset, effects, keyframes, and transitions).
Change it with **`video_timeline { id?, ops: [...] }`**: a list of steps applied in order, **all or nothing** (one undo step for the person;
a mistake comes back as a sentence naming the step and nothing changes). Give your own `id` to `addTrack` / `addClip` to refer to it in
later steps of the same call. Call **`video_catalogue`** once to see every effect with its parameter ranges, transitions, easings and
keyframe properties.

| Step | Fields |
|---|---|
| `addTrack` | `id?`, `name?`, `index?` (0 = bottom) |
| `setTrack` / `removeTrack` | `trackId`, (`name?`, `hidden?`) |
| `addClip` | `id?`, `trackId?`, `start?`, `duration?`, `trimIn?`, `name?`, one of `shotId` (scene), `asset` (library path of image, svg, video or audio), `text: {content, size?, color?, weight?}`; `volume?`, `layout?: {x,y,scale,rotation,opacity}` |
| `splitClip` | `clipId`, `at` (timeline seconds, inside the clip) |
| `trimClip` | `clipId`, `edge: "start" \| "end"`, `to` (timeline seconds) |
| `moveClip` | `clipId`, `start`, `trackId?` (exact; an overlap is an error that says where the free space starts) |
| `duplicateClip` / `removeClip` | `clipId` (`ripple?` closes the gap) |
| `setClip` | `clipId`, `name?`, `x y scale rotation opacity?`, `text? textSize? textColor? textWeight?`, `volume? muted?` |
| `addKeyframe` | `clipId`, `property`, `t` (seconds **from the clip start**), `value` (number or `#rrggbb`), `easing?` |
| `removeKeyframe` / `moveKeyframe` / `setKeyframeEasing` | `clipId`, `property`, `t` (`from`,`to`; `easing`) |
| `addEffect` / `setEffect` / `removeEffect` | `clipId`, `kind` or `effectId`, `variant?`, `easing?`, `params?` |
| `setTransition` / `removeTransition` | `from`, `to` (two clips that touch on one track), `kind`, `duration?`, `easing?` / `id` |

Layout is in fractions of the frame: `x`,`y` = centre (0..1), `scale` 1 = fits inside the frame (contain), `opacity` 0..1.

**A photo or video that must fill the frame (cover).** `scale` 1 is *contain*, so a photo whose aspect differs from the frame leaves bars.
Set the clip `layout.scale` to the cover factor `max(frameAspect / imageAspect, imageAspect / frameAspect)` (aspect = width / height; read the
image size first, never guess it; the frame size is in `video_get`), times a margin of about 1.05. Example: a 3:2 landscape photo (1.5) in a 9:16 frame
(0.5625) needs `1.5 / 0.5625 = 2.67`, so use `layout.scale` of about 2.8, not 1.9. `kenBurns` multiplies on top of `layout.scale`, so keep `scaleFrom >= 1`
(zooming out below 1 re-opens the bars) and keep the pan small: the image can move by at most `(coverScale * scaleFrom - cover) / 2` of the frame per side
without showing a bar, so with a 1.05 margin prefer `scaleFrom: 1.05` and `scaleTo: 1.3` with `panX/panY` of at most 0.05.

### Choosing effects and keyframes

- **Fades**: `fadeIn` / `fadeOut` (`duration`) on any clip, audio too. **Title**: a `text` clip with `textIn` (variants `fade slideUp slideDown pop typewriter`)
  and `textOut`. **Photo motion**: `kenBurns` (`scaleFrom/To`, `panXFrom/To`, `panYFrom/To`, `easing`) on an image or video clip, instead of
  hand-made keyframes. **Look**: `colorGrade` (brightness, contrast, saturation), `blur`. Several effects on one clip apply in order.
- **Keyframes** are for motion an effect cannot do: a value at clip time `t`, the `easing` shapes the way to the *next* keyframe; before the first
  and after the last the value is held. Properties: `x y scale rotation opacity`, `color` (text), `volume` (audio and video clips, 0..2),
  `param.<key>` (a scene slider, so the 3D scene itself can change over the clip), `fx.<effectId>.<param>`.
  Use two keyframes for a move, three or more sparingly; `easeInOut` is the calm default, `easeOut` for arrivals, `expo` for snaps.
- **Transitions** (`crossfade slideLeft slideRight wipeLeft wipeRight`, 0.1 to 3 s) sit on the cut between two touching clips; they do not change the
  total length. A scene-to-scene crossfade re-renders both scenes while it plays, so keep it short (0.5 to 1 s).

### Audio

`asset` of an audio file (or a video) on an audio-only track plays in the preview and is **mixed into the MP4** (AAC); GIF has no sound.
`trimIn` starts inside the file, `start` places it on the timeline, `volume` 0..2 (1 as recorded, keyframe it to duck under a voice),
`muted: true` silences a clip (a video clip keeps its picture). Fade music with `fadeIn` / `fadeOut` effects. A file without sound is skipped.
Background music should end with the video: set `duration` to the video length and add a `fadeOut` of 1 to 2 s.

### Determinism rules

The picture is a pure function of the timeline time `t` (keyframes, effects and transitions included), so preview and export match frame
for frame. Never rely on real time, randomness or playback state; express every motion as keyframes, effects or `t`-driven scene code. Editing
a clip never rewrites scene code: to move a 3D object over time use a scene `param.*` keyframe or change the code with `video_update`.

### Example: "a 9:16 video of 8 seconds: animated title, photo with Ken Burns, background music"

1. `asset_list {kind: "image"}` and `asset_list {kind: "audio"}` (the example photo is a 3:2 landscape, so `layout.scale` 2.8 covers a 9:16 frame); use what the person has, or `asset_add` / `asset_download` the files
   (keep the returned library `path`). Ask if neither exists.
2. `video_create { name, aspect: "9:16", shots: [{ id: "bg", duration: 8, camera: {preset: "slow-drift"}, code: <simple gradient or particle scene> }] }`
   (a video needs at least one shot; it is the base layer under the photo and title).
3. One `video_timeline` call:
   ```json
   { "ops": [
     { "op": "addTrack", "id": "photos", "name": "Photo" },
     { "op": "addClip", "id": "photo", "asset": "images/beach.jpg", "trackId": "photos", "start": 0, "duration": 8,
       "layout": { "scale": 2.8 } },
     { "op": "addEffect", "clipId": "photo", "kind": "kenBurns", "params": { "scaleFrom": 1.05, "scaleTo": 1.3, "panXTo": 0.04 } },
     { "op": "addEffect", "clipId": "photo", "kind": "fadeIn", "params": { "duration": 0.6 } },
     { "op": "addTrack", "id": "titles", "name": "Titles" },
     { "op": "addClip", "id": "title", "trackId": "titles", "start": 0.8, "duration": 4.5,
       "text": { "content": "Summer 2027", "size": 0.09 }, "layout": { "y": 0.78 } },
     { "op": "addEffect", "clipId": "title", "kind": "textIn", "variant": "slideUp", "params": { "duration": 0.7 } },
     { "op": "addEffect", "clipId": "title", "kind": "textOut", "variant": "fade" },
     { "op": "addTrack", "id": "music", "name": "Music" },
     { "op": "addClip", "id": "song", "asset": "audio/chill.mp3", "trackId": "music", "start": 0, "duration": 8, "volume": 0.8 },
     { "op": "addEffect", "clipId": "song", "kind": "fadeIn", "params": { "duration": 1 } },
     { "op": "addEffect", "clipId": "song", "kind": "fadeOut", "params": { "duration": 1.5 } }
   ] }
   ```
4. Revisions in chat are small steps on the same clips: "cut the photo to 3 seconds" is `trimClip { clipId: "photo", edge: "end", to: 3 }`
   (call `video_get` first if you do not have the id); "add a fade" is `addEffect fadeOut`; "move the title later" is `moveClip`.
5. `video_export { format: "mp4" }` when asked.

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
