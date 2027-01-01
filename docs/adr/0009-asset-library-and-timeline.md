# ADR-0009: One asset library under the data dir, and a multi-track timeline model

- Status: accepted (beta)
- Date: 2027-01-01
- Deciders: owner (Zemetia)

## Context

Before this ADR the Video AI beta kept files in three unrelated places under `ARCHA_DATA_DIR`: project specs in `videos/<id>/`,
per-project pictures in `cache/video/<id>/assets/`, and exports in `exports/video/`. Pictures placed on the canvas, SVGs, 3D models
and downloads had no shared home. The owner wants every asset (imported, downloaded, AI-made, rendered) in one tidy, explorable
place, and wants videos to be cut, arranged and keyframed like in Remotion.

## Decision: asset library (stage A/B)

1. **One root: `<data dir>/assets/`** (the data dir is `ARCHA_DATA_DIR` or the default, one per install, shared by desktop, CLI and MCP).
   No second location. `[project]-data` in the request means this data dir.
2. **Fixed top-level folders**, created on open; users may add sub-folders anywhere below them:
   `images/ svg/ video/ audio/ models3d/ textures/ fonts/ scenes/ downloads/ misc/` and
   `generated/video/ generated/images/ generated/models3d/`.
   The kind of a file comes from its extension (`archa-assets::layout`); files made by ArchaDev (exports, AI output) go to `generated/...`.
3. **Index `assets/.index.json`** (new crate `archa-assets`, no Tauri): per file `path` (relative, `/`), `kind`, `origin`
   (`imported | downloaded | ai-generated | exported`), `size`, `sha256`, `addedAt`, and optional `width/height/duration/source`.
   Written atomically (temp file, then rename). Identical content is stored once (SHA-256 dedupe). `rescan()` reconciles the index with the disk,
   so files copied in by hand show up and deleted files disappear.
4. **Safe paths.** Every path from the UI or the agent is a library-relative string checked by `safe_path`: no `..`, no absolute or
   drive/UNC paths, no hidden or reserved segments, symlinks never followed out of the root. All file work happens in Rust.
5. **Migration, never loss.** On start the library moves `exports/video/*` into `generated/video/` (indexed as `exported`) and *copies*
   (never deletes) per-project pictures from `cache/video/<id>/assets/` into `images/`, deduplicated. Running it twice changes nothing.
   A spec's asset `file` is either a library path (`images/photo.png`, new) or a legacy bare name (still read from the old cache).
6. **Thumbnails** live in `cache/thumbs/<sha256>.jpg` (cache, not library) so the library stays clean and rebuildable.
7. **Front ends** reach it only through `archa-api` (tools `asset_list`, `asset_search`, `asset_add`, `asset_download`; desktop commands for the explorer).
   Downloads follow the existing network rules of the app and land in `downloads/` with origin `downloaded`.

## Decision: timeline model (stage C), recorded now so the library fits it

- A project spec gets `tracks: Track[]`; a track holds `clips` with `start`, `duration`, `trimIn`, `trimOut`, a `kind`
  (`scene | video | image | text | audio | effect`), an optional `assetPath` (library path) and animatable `props`.
- Properties animate with **keyframes** `{ t, value, easing }`; evaluation is a pure function of time `t`
  (deterministic, frame-accurate), so preview and export stay identical.
- Today's `shots` become clips on track 1 (spec version bump with an automatic, tested migration; old projects keep working).
- Export renders the merged composition frame by frame (three.js + layers + text), FFmpeg muxes; audio is mixed into the MP4 when it fits the beta.

## Consequences

- One place to back up, browse and clean. Old locations keep working through migration and legacy-name fallback.
- The index is rebuildable from the disk (hashes are recomputed by `rescan`), so a corrupt index is an error the UI can offer to rebuild, never data loss.
- The timeline lands in later steps of the same PR; the PR will be large. Split proposal: (1) library crate + tools, (2) Assets UI, (3) timeline model + export, (4) keyframes/effects/tools.
