# ADR-0008: Saving to `.archa` files, and where video projects are saved

- Status: accepted
- Date: 2027-01-01
- Deciders: owner (Zemetia)

## Context

Until now `save_document(path)` was rejected ("saving to a .archa file is not available yet") and Save copied an opened
`.archa` into the SQLite store. The UI (Ctrl+S, Ctrl+Shift+S, "Save as .archa" on the start screen) promised real files.
v1 (`packages/formats/src/archa.ts`, `packages/host/src/files.ts`) is the reference for the format and the save flow.

## Decision

1. **Format = v1's `encodeArcha`**: a zip with `manifest.json`, `document.json` (`meta`, `variables`, `comments`) and
   `pages/<pageId>.json` (`rootId` + the nodes of that page's subtree). Written as format version 5, so v1 and v2 open
   each other's files. `archa-storage::legacy::archa_file::encode` is the inverse of `decode`; tests assert that every v1
   fixture survives decode, encode, decode unchanged, and that a second save is byte-for-byte stable.
2. **Images stay as they are in the node** (`asset:` reference, URL or `data:`); v1 opens `data:` sources and moves them
   into `<name>-data/assets/` itself. Nothing is rewritten on save, so nothing is lost.
3. **Atomic write**: temp file in the same folder, `sync_all`, rename over the target; the temp file is removed on any
   failure and the previous file is never touched by a failed save. IO errors become one sentence
   (`cannot save <path>: the folder does not exist / access was denied ... / the disk is full`).
4. **Save semantics** (`Api::save_document(doc, path)`):
   - `path` given (first save, Save As): normalised to an absolute `.archa` path; the document becomes backed by that file
     (`source = legacy`, `origin = path`); a document still called "Untitled" takes the file name (as v1); the data folder
     `<name>-data/` (and a pre-1.7.3 `<name>-asset/`) is copied beside the new file, never moved or deleted at the source.
   - no `path` and the document has a file: written back in place.
   - no `path` and no file: saved into the store (unchanged; MCP/CLI use this).
   - A document moved into a file has its stored copy removed after the file is on disk.
   - A path that another open tab already owns is refused (`conflict`).
   - Disk work happens outside the workspace lock. An edit that lands during the write leaves the document dirty.
5. **Unsaved state**: documents backed by a file are `dirty` after an edit until saved (tab dot, confirm on close: these
   already existed in the UI). Store documents are persisted on every edit as before (autosave and recovery unchanged).
   Documents backed by a file have no crash backup yet (same as `.archa` documents opened in v2 before this change).

## Video projects (Video AI mode)

Video projects are not documents and are not `.archa` files: they live in the store (`video_save`, with their assets in
the asset library), saved by the video studio on every change. So:

- Ctrl+S in the video studio must **not** call the `.archa` `save()`; it should flush the project through `video_save`
  and say "Saved". That call is what showed the `.archa` error toast on the timeline screen. The fix belongs to the
  timeline UI (PR 78, `video-ai-beta`), which is why it is not touched here.
- Portable copy: a **bundle** (`.archavideo`, zip: `project.json` = spec + scene code, `assets/` = the files its clips use)
  with `video_export_bundle(id, path)` / `video_import_bundle(path)` in `archa-api`, reusing `write_atomic` from
  `archa-storage::legacy`. Proposed contract only; to be built on top of PR 78's `archa-video` / `archa-assets`.
