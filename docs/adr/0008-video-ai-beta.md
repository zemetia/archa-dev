# ADR-0008: Video AI (beta): three.js scenes from the agent, frames pushed to an FFmpeg sidecar

- Status: accepted (beta)
- Date: 2027-01-01
- Deciders: owner (Zemetia)

## Context

The owner wants a "Video AI" mode: the person describes a video, the agent writes **three.js animation code** (not a
generative video model), the studio plays it, the person revises it by chat or sliders, and it exports MP4 or GIF.
Rendering needs WebGL, which only the webview has; encoding needs FFmpeg.

## Decision

1. **New crate `archa-video`** (`crates/common`, depends on `archa-core` only, no tauri). It owns the JSON spec
   (aspect, shots, camera, params), validation, the project store (`videos/<id>/video.json` + `scenes/<shot>.js`) and
   the FFmpeg encoder session. Pictures and renders live in `cache/video/<id>`, never in the project.
2. **Spec apart from code.** Sliders edit `params` / `camera` / `duration`; scene code reads `ctx.params[key]`, so a
   tweak never rewrites code. The camera is a preset id + numbers (`data/camera-presets.json`, read by Rust *and* the
   UI, one file). Scene rules (`data/scene-rules.json`) are shared the same way.
3. **Time-driven scenes.** A scene defines `renderAt(t, ctx)`; there is no real-time clock. The preview and the export
   call the same function with `t = n / fps`, so the export is the preview frame for frame. The sandbox shadows
   `Date.now`, `performance.now`, `Math.random`, timers and network APIs, and a probe renders one frame twice and warns
   when the pixels differ.
4. **Sandbox.** Scene code runs in an `<iframe sandbox="allow-scripts">` (opaque origin, no parent, no storage) that
   navigates to `/video-sandbox.html` (a real document emitted by Vite, *not* `srcdoc`: in the packaged WebView2 app a
   `srcdoc` frame's script request bypasses the Tauri protocol and dies with `ERR_CONNECTION_REFUSED`). The document carries its own CSP (`default-src 'none'`, `connect-src 'none'`). three.js is bundled locally (a classic IIFE
   script built by Vite), never loaded from a CDN. The app CSP gains `frame-src 'self' blob:`.
5. **Export route.** The webview renders each frame in a hidden sandbox at the export size and pushes it as a **raw
   IPC body** (`video_export_frame`, job id in a header) to Rust, which writes it to FFmpeg's stdin. This is the one
   exception to "no big byte arrays over IPC" (rule 13): the pixels only exist in the webview; the *file*, the job id,
   cancellation (`cancel_export`), progress (`export:progress`, phases `frames` and `encode`) and the OS notification
   stay in Rust and reuse the existing export job machinery. Frames are JPEG (q95); FFmpeg makes H.264 MP4 or a
   palette GIF.
6. **FFmpeg.** Looked up at `<data_dir>/plugins/ffmpeg/bin/ffmpeg.exe` (an official plugin, downloaded on first use, not
   bundled: the installer does not grow) and then on `PATH`.
7. **Agent tools** `video_create`, `video_update`, `video_get`, `video_list`, `video_add_picture` (copies a photo into
   the asset cache, for 2.5D) and `video_export` go through `archa-api`
   like every tool; the IPC server tells the desktop (`video:changed`), and `video_export` parks an export intent the
   open UI takes and runs as a normal export job card.

8. **Framing across ratios.** The camera keeps the horizontal FOV of 16:9 on every ratio (vertical FOV grows on tall
   frames, capped at 100 degrees), so a scene never needs shrinking for 9:16; 2.5D layers are sized from that FOV and
   cover-cropped so a photo is never stretched.

9. **Format lives in the spec.** `aspect`, `resolution` and `fps` are stored in the project spec (one source of truth, read
   and written by the Format panel and by `video_get` / `video_update`). `resolution` is pixels of the short side
   (240-2160; 1080 default); `Aspect::pixels` in `archa-video` is the authority and `engine/aspect.ts` mirrors it
   (even sizes, long side capped at 4096). Export uses the spec's resolution; the scene never depends on it.
   Export time and size in the panel are estimates from measured rates (`engine/format.ts`).

## Consequences

- The beta plays a scene per shot; the canvas gets a poster image of the video ("Place on canvas"), not a playable node.
- Rendering speed is bounded by WebGL and JPEG encoding in the webview; measurements are in the PR.
- The `ffmpeg` plugin asset is a static GPL build published as a release asset; its digest is filled in at publication.
