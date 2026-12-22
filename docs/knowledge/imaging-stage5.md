# Stage 5 — Imaging Notes & Deferred Items

Summary of imaging features ported in Stage 5 (`feat/tauri-stage5-imaging`, PR #49) and items explicitly deferred to follow-up stages so parallel work does not conflict:

## What is active now
- `crates/common/archa-imaging`: pure-Rust `codec` (`sniff_mime`, `decode` with 64 MP / `image::Limits` cap, `decode_data_url`, `encode_png`, `encode_jpeg`, `encode_data_url`, `compress_to_fit`), `crop`, `flip`, `filters` (O(1) sliding-window box blur), `resize` (Catmull-Rom), `mask` (`apply_mask`), and full Cb/Cr `chroma_key` (deterministic border tie-break, feather, despill).
- `crates/common/archa-api`: `Api::chroma_key_image`, `Api::process_image`, and MCP tool `place_image` (`url` for `data:`, local file, or `http(s)`; `parent`; `fillOf`; `width`/`height` validated in `(0, 20000]`; `transparent` chroma key with `background-remover` plugin fallback and explicit `notes` on failure).
- `apps/desktop`: thin commands `chroma_key_image` and `process_image`.
- `packages/platform`: `ImagingApi` (`chromaKey`, `process`), plus `archa.segment` and `archa.onModelProgress` wired to `remove_background` and `plugin:progress`.
- `skills/`: `design-images` and `design-transparent` (with `references/prompts.md`) copied from `v1.20.0` (LF, no BOM) with a status note pointing `generate_image` / **Settings → Model APIs** to Stage 6 (AI).

## Sidecar wire contract (`plugins/background-remover`)
Confirmed in `plugins/background-remover/src/main.rs`:
- `rgbaBase64`: raw base64-encoded PNG bytes (`out.rgba_png`), no `data:` prefix.
- `maskBase64`: raw base64-encoded grayscale PNG bytes (`out.mask_png`), no `data:` prefix.

## Deferred items / Roadmap for next stage
1. **`ImageNode` fields (`crop`, `flip_x`, `flip_y`, `filters`) in `crates/common/archa-models`:** Deferred to avoid modifying `crates/common/archa-export/tests/export.rs` (5 `ImageNode { ... }` literals) while parallel PDF export work is in flight. **Known data-loss caveat until landed:** saving an imported Electron v1.20.0 document into the v2 store currently drops `crop`, `flipX`, `flipY`, and `filters` (they are reported in `ImportReport::unknown_fields`, not dropped silently; covered by `imaging_tools::legacy_image_node_reports_crop_flip_filters_in_import_report`). Next stage must add those fields to `ImageNode` (plus update the 5 test literals in `archa-export`).
2. **`archa_imaging::apply_mask`:** Implemented and unit-tested, waiting for a caller in a follow-up stage when Rust-side mask compositing replaces the renderer canvas path.
3. **`place_image` `ref` / `selector` / `capture` parameters (Electron `packages/protocol/src/tools.ts`):** Deferred until the in-app browser port exposes element lookup and screenshot capture to `archa-api`.
4. **`generate_image` MCP tool & Settings → Model APIs:** Deferred to Stage 6 (AI).
