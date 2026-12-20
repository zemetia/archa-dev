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

`export_with_progress(doc, format, preset, &mut |p| ...)` reports `ExportProgress` (`load`, `images`, `page`, `finish`); the
desktop shell forwards it to the UI as the `export:progress` event.

## Layout

`src/lib.rs` holds public exports only. `src/error.rs` holds this crate's one error type. Logic lives in the
sub-modules; integration tests live in `tests/`.
