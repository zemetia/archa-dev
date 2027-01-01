# ADR-0010: Timeline composition, undo history and frame-exact video layers (stage C1)

- Status: accepted (beta)
- Date: 2027-01-01
- Deciders: owner (Zemetia)

## Context

ADR-0009 announced a multi-track timeline. Stage C1 builds the model, the edit operations, the UI, the merged preview and the
merged export. Keyframes and effects (C2) and agent tools for the timeline plus audio (C3) stay out.

## Decisions

1. **Shots stay, clips play them.** `VideoSpec.shots` are the scene *sources* (code, camera, params, length). `VideoSpec.tracks`
   (spec `version: 2`) hold `Clip`s: `scene` (plays a shot, `shotId`), `video`, `image` (raster and SVG), `text`, `audio`
   (placeholder: stored and shown, not mixed yet). Times are seconds; a clip's out point is `trimIn + duration`; tracks are stacked
   bottom first; clips on one track never overlap (`timeline_check`, and the TS edit logic never produces overlaps).
2. **Upgrade on load, never a break.** A file without `tracks` (version 1) gets one track with the shots back to back
   (`archa_video::upgrade`, idempotent, tested). `reconcile` also runs after every agent patch: a new shot gets a clip at the end of the
   scene track, a removed shot loses its clips, a clip longer than its source is clamped, and `retime_shot` makes clips that played the
   whole old source follow a new shot length (ripple). The UI deletes a shot together with its last scene clip.
3. **Composition is a pure function of `t`.** `sceneAt(spec, t)` (the base picture: the scene clip on the lowest active track,
   black when none) plus `overlayLayers(spec, t)` (image, video, text; bottom track first). Preview and export draw the overlays with
   the same `drawLayers` over the scene picture, so they match frame for frame. The last frame stays covered (`t` = end keeps
   the clips that end there).
4. **Edit logic is pure and separate from React** (`engine/clips`): split at the playhead, trim either edge (clamped by neighbours and
   the source length), move with nearest-free-slot placement (also across tracks), duplicate, delete (optional ripple), snap to clip
   edges and playhead, retime. **Undo/redo** is a generic `History<VideoProject>` in the studio store (snapshots share structure,
   100 steps, edits with the same `coalesceKey` within one second merge, so one slider drag is one step). An edit made by the agent
   starts a fresh history.
5. **Video layers in the export are frame exact by extraction, not by seeking.** Before rendering, Rust/FFmpeg writes the frames a
   clip needs (`-ss trimIn`, `fps` filter at the project fps, JPEG, scaled to the export size) into `cache/video-frames/<key>`; the key
   is the file hash + start + fps + size, so the same request is reused. Frame `n` of a layer is `round((localT - trimIn) * fps)`.
   This never depends on `<video>` seek timing, so the export is the same on every run. *Rejected:* `requestVideoFrameCallback` /
   `currentTime` seeking in the export (not deterministic across codecs and machines) and FFmpeg `overlay` graphs (would split the
   composition between two engines). The **preview** uses a `<video>` element (blob of the library file, up to 64 MB) because it has
   to play in real time; it can be a frame off while scrubbing, the export is the reference.
6. **Probing** a video (duration, size) reads the `ffmpeg -i` banner, so the FFmpeg plugin is enough (no `ffprobe`). The same tool
   makes poster thumbnails for videos and GIFs in the Assets tab (cached by content hash under `cache/thumbs`).
7. **Rust owns the files and projects**: `video_new`, `video_rename`, `video_duplicate`, `video_clip_frames`,
   `video_read_clip_frame`, `video_probe` are thin desktop commands over `archa-api`. Frames of a clip never cross IPC as arrays
   except one JPEG at a time as a raw response (same rule as asset previews).

8. **Save/load contract for other features** (for example saving a video project inside a `.archa` file). A video project is
   exactly `VideoProject { spec, scenes }` (camelCase JSON, `spec.version` 2, `spec.tracks` included). There is one way in and one
   way out, in this order of layers: `archa_video::VideoStore::{save, load}` (validates, writes atomically, upgrades old files on
   load) <- `Api::{video_save, video_get}` <- desktop commands `video_save` / `video_get` <- `getPlatform().video.{save, get}`.
   The studio writes through that path 400 ms after an edit and flushes a pending edit when the project is switched or closed.
   A caller that stores a project elsewhere must keep `spec` and `scenes` together and restore it through `video_save`, never by
   writing files under `videos/`. The project does **not** embed media: clips name library files (`assetPath`, shot `assets[].file`);
   a bundle format has to carry those files (see `Api::asset_usage` for the list of references) or accept missing-file clips.

## Consequences

- Deleting a scene clip deletes its shot (and scene code); undo restores both because the history keeps whole projects.
- Overlap-free tracks keep the model simple; transitions (C2) will add an explicit overlap object instead of relaxing this.
- Video layers cost one FFmpeg run per clip before the first frame; later exports of the same clip are instant.
- Audio clips are data only; C3 decides the mixing.
