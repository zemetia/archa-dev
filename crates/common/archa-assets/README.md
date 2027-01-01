# archa-assets

The asset library of ArchaDev: every image, SVG, video, 3D model, texture, audio file, font and generated render
lives in one folder tree, `<data dir>/assets/`, described by an atomically written index (`.index.json`).

- `layout`: the fixed top-level folders and how a file extension maps to an asset kind.
- `safe_path`: the only way a relative path from the UI or the agent becomes a real path (no `..`, no absolute paths).
- `model`: `AssetEntry`, `AssetKind`, `Origin`, and the index file.
- `store`: import, list, search, folders, rename, move, delete, dedupe by SHA-256.
- `migrate`: moves files from the pre-library locations without losing data.

No Tauri, no network. Callers (`archa-api`) do downloads and decide what may be fetched.
