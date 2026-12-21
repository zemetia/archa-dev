# Testing and parity strategy

## Layers

| Layer                 | Where                                             | Tool                                                                     | Runs in CI               |
| --------------------- | ------------------------------------------------- | ------------------------------------------------------------------------ | ------------------------ |
| Rust unit/integration | `crates/*/*/tests`, `apps/{cli,mcp}/tests`        | `cargo test --workspace`                                                 | yes                      |
| Static                | whole workspace                                   | `cargo fmt --check`, `cargo clippy -D warnings`, `cargo deny check`      | yes                      |
| Boundary              | `scripts/check-boundaries.mjs`                    | node (+ `cargo metadata` for the Rust half), Biome `noRestrictedImports` | yes                      |
| TS unit               | `packages/platform` and features                  | vitest                                                                   | yes                      |
| TS static             | whole repo                                        | `tsc` per package, Biome lint/format                                     | yes                      |
| Bindings drift        | `packages/bindings/src/generated`                 | `pnpm bindings` then `git diff --exit-code`                              | yes                      |
| Parity                | `crates/*/tests/parity*` + Electron repo fixtures | `cargo test --test parity`                                               | yes, once fixtures exist |
| Smoke (shell)         | built app                                         | `cargo tauri build --debug` opens, `invoke` round trip                   | nightly / manual         |
| E2E                   | built app                                         | Playwright-style driver (later)                                          | later                    |

## Parity: how to prove a port matches

1. **Capture** inputs and outputs from the Electron app (script in the Electron repo writes `fixtures/<module>/<case>/{input,expected}`).
2. **Commit** them under the crate's `tests/fixtures/` (large binaries via Git LFS if needed).
3. **Assert** with a comparator per type:
   - JSON / documents: canonical JSON equality (sorted keys).
   - Pixels: exact for deterministic ops, otherwise max per-channel delta and a percentage of differing pixels, thresholds in the test file.
   - PDF: page count, extracted text equality, embedded image count and dpi, file size within a band, optional pixel diff after rasterising at 150 dpi.
   - HTTP requests (AI providers): identical method, URL, headers (minus secrets) and body.
4. A parity test is **required before** the TS implementation is deleted. No exception.
5. Tolerances live next to the test with a one-line reason; widening one needs a reviewer.

## Conventions

- Every crate's behaviour is tested through its public API in `tests/`; unit tests in `src/` only for private helpers.
- Tests never touch the real user data dir: use `tempfile`, `Storage::in_memory()` / `Api::in_memory()`, or set `ARCHA_DATA_DIR` to a temp dir for a spawned binary (the CLI tests do).
- Not-yet-implemented paths are tested too: they must return the `NotImplemented` error, not panic.
- Unfinished or flaky tests are `#[ignore]` with a reason, never deleted silently.
- UI features are tested at the hook/api level with `setPlatform(mockAdapter)`; no test imports Tauri or Electron.

## Commands

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
node scripts/check-boundaries.mjs
pnpm typecheck && pnpm lint && pnpm test
pnpm bindings && git diff --exit-code packages/bindings
```
