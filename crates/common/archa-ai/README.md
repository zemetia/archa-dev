# archa-ai

AI providers (OpenRouter first) and the agent loop/plan. Builds requests; the HTTP transport is injected.

## Depends on

`serde`, `serde_json`. No HTTP client yet: callers (api/CLI/shell) execute the `HttpRequest` this crate builds.

**No `tauri` dependency allowed** (enforced by `scripts/check-boundaries.mjs` and `deny.toml`).

## Usage

```rust
use archa_ai::{ChatRequest, Message, providers::{Provider, openrouter::OpenRouter}};

let p = OpenRouter::new("sk-or-...");
let req = p.build_request(&ChatRequest::new("anthropic/claude-sonnet", vec![Message::user("hi")])).unwrap();
assert!(req.url.ends_with("/chat/completions"));
```

## Layout

`src/lib.rs` holds public exports only. `src/error.rs` holds this crate's one error type. Logic lives in the
sub-modules; integration tests live in `tests/`.
