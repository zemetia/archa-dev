# archa-export

Document export: PDF, SVG, PNG, plus the shared quality presets.

## Depends on

`archa-core`, `archa-models`. Will later use `archa-imaging` (image planning for PDF); if it does, add that edge to
`ALLOWED` in `scripts/check-boundaries.mjs` and to `docs/blueprint/02-module-boundaries.md`.

**No `tauri` dependency allowed** (enforced by `scripts/check-boundaries.mjs` and `deny.toml`).

## Usage

```rust
use archa_export::{ExportFormat, QualityPreset, export};
use archa_models::Document;

let bytes = export(&Document::new("Deck"), ExportFormat::Pdf, QualityPreset::Standard);
// Err(ExportError::NotImplemented("pdf")) until phase 2 lands.
assert!(bytes.is_err());
```

Real exports write the file themselves: `export_to_file(doc, format, preset, &path, &job, &mut |p| ...)` returns the path
and size (`ExportOutcome`), never a big byte array. An `ExportJob` is a `JobId` plus a `CancelToken`; every
`ExportProgress` carries the `job_id`, and a cancelled job ends with `ExportError::Cancelled` and no file. The desktop
shell forwards progress to the UI as the `export:progress` event. The in-memory `export` is for tests and previews.

## Layout

`src/lib.rs` holds public exports only. `src/error.rs` holds this crate's one error type. Logic lives in the
sub-modules; integration tests live in `tests/`.
