# Official First-Party Plugins

This directory contains official ArchaDev plugins built and packaged **separately** from the core desktop installer.

> **Isolation rule:** Nothing inside `plugins/` is compiled into `apps/desktop` or bundled in the Tauri installer (`tauri.conf.json`). This rule is enforced by `scripts/check-boundaries.mjs`.

## Directory Structure

Every plugin lives in its own folder:

```text
plugins/
  README.md
  <plugin-id>/
    plugin.json          # Plugin manifest (metadata, files, SHA-256, capabilities)
    README.md            # Docs, model URLs, licenses, build instructions
    Cargo.toml           # Standalone crate (NOT a member of root Cargo.toml workspace)
    src/                 # Sidecar executable source
    tests/               # Unit tests (+ optional skipped integration test)
    assets/              # Optional UI assets
    scripts/package.ps1  # Build + package release archive & checksums
```

## Loading Strategy: Sidecar Executable

Official compute-heavy plugins (such as `background-remover`) run as a **sidecar executable** invoked by `archa-api` over stdin/stdout JSON lines, rather than as a dynamic library (`cdylib`):

1. **Crash & GPU driver isolation:** Mirrors the Electron app's `ml-host` utility process. An ONNX Runtime crash or DirectML GPU hang cannot crash the desktop app or lose open documents.
2. **Complete memory reclamation:** When the sidecar exits, the OS reclaims 100% of model RAM/VRAM (~0.5–1 GB for BiRefNet lite).
3. **No Rust ABI fragility:** Works independently of the Rust compiler version used to build the host app.
4. **Small core installer:** Heavy runtimes (`onnxruntime.dll`, `DirectML.dll`) and ML weights are downloaded into `<data_dir>/plugins/<plugin-id>/` only when the user clicks **Install plugin**.

## Manifest Format (`plugin.json`)

```json
{
  "id": "background-remover",
  "version": "0.1.0",
  "name": "Hapus Background",
  "description": "...",
  "license": "MIT",
  "homepage": "https://github.com/zemetia/archa-dev",
  "platform": "windows-x86_64",
  "entrypoint": "bin/archa-bg-remove.exe",
  "runtimeLib": "runtime/onnxruntime.dll",
  "capabilities": {
    "commands": ["remove_background"],
    "mcpTools": ["remove_background"],
    "uiActions": ["image.removeBackground"]
  },
  "files": [
    {
      "path": "models/birefnet-lite.onnx",
      "url": "https://huggingface.co/onnx-community/BiRefNet_lite-ONNX/resolve/main/onnx/model.onnx",
      "bytes": 224005088,
      "sha256": "...",
      "kind": "model",
      "required": true
    }
  ]
}
```

## Build & Publish

1. Build and stage a release package using the plugin's script, e.g.:
   ```powershell
   .\plugins\background-remover\scripts\package.ps1
   ```
2. Upload the generated artifacts (sidecar binary, runtime DLLs, and `plugin.json`) to a GitHub Release tagged `plugin-<id>-v<version>` (or any static HTTPS server).
3. Users can override the download base URL via the `ARCHA_PLUGIN_BASE_URL` environment variable or in **Settings → Plugin**.
