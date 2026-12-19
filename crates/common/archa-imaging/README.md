# archa-imaging

Pure image processing on raw RGBA buffers: chroma key, resize planning, encode-format choice.

## Depends on

`thiserror` only; works on plain byte buffers so it is trivially testable and napi-rs friendly.

**No `tauri` dependency allowed** (enforced by `scripts/check-boundaries.mjs` and `deny.toml`).

## Usage

```rust
use archa_imaging::{ChromaKey, RgbaImage};

let mut img = RgbaImage::new(1, 1, vec![0, 255, 0, 255]).unwrap();
ChromaKey::green().apply(&mut img);
assert_eq!(img.pixels()[3], 0); // green became transparent
```

## Layout

`src/lib.rs` holds public exports only. `src/error.rs` holds this crate's one error type. Logic lives in the
sub-modules; integration tests live in `tests/`.
