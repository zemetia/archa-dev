# Module porting order

Ordered by (risk x coupling), cheapest and most self-contained first. Each row names the Electron source, the target
crate, how it is called during the transition, and the parity oracle.

| #   | Module                                                         | Electron source                                                       | Target crate                                               | Transition call         | Parity oracle                                                                                                        |
| --- | -------------------------------------------------------------- | --------------------------------------------------------------------- | ---------------------------------------------------------- | ----------------------- | -------------------------------------------------------------------------------------------------------------------- |
| 1   | PDF export                                                     | `main/pdf/*` (plan, encode, print, optimise)                          | `archa-export::pdf` (+ `archa-imaging`)                    | napi-rs from main       | Render fixture docs both ways; compare page count, text extraction, image dpi, file size band, pixel diff at 150 dpi |
| 2   | Image processing (chroma key, resize, compress, format choice) | `packages/protocol/pdf-export.ts`, renderer `lib/removeBackground.ts` | `archa-imaging`                                            | napi-rs                 | Byte-for-byte on RGBA outputs for deterministic ops; tolerance for resampling                                        |
| 3   | AI providers (OpenRouter)                                      | `ProvidersPage`, `packages/agents`                                    | `archa-ai::providers`                                      | napi-rs / Tauri command | Recorded request/response fixtures; request bodies identical                                                         |
| 4   | Document and file IO (`.archa`, storage, importers)            | `packages/formats`, `packages/host`                                   | `archa-models`, `archa-storage`                            | napi-rs                 | Round-trip every fixture `.archa`; hash equality of canonical JSON                                                   |
| 5   | Updater                                                        | electron-builder publish + autoUpdater                                | `apps/desktop/src/updater.rs`                              | Tauri only              | End-to-end against a staging manifest                                                                                |
| 6   | Agent loop, tools, MCP                                         | `packages/agents`, `packages/mcp`                                     | `archa-ai::agent`, `archa-tools`, `apps/mcp` (`archa-mcp`) | Tauri command, CLI      | Scripted tool-call transcripts; same document after replay                                                           |
| 7   | Background removal (ONNX)                                      | `main/ml-host.ts`, `models.ts`                                        | `archa-imaging` + `ort`                                    | napi-rs                 | IoU of masks on a fixture set >= 0.99                                                                                |
| 8   | **Browser control (CDP)**                                      | `main/browser*.ts`                                                    | `archa-tauri-browser`                                      | Tauri only              | Acceptance script in [07-cdp-spike.md](07-cdp-spike.md); **spike starts early, port finishes last**                  |

## Why this order

- PDF and imaging are pure functions of their inputs: easy to test, big payoff (largest Electron-specific cost: printing through Chromium).
- AI providers are thin HTTP builders; low risk, unblocks the agent loop.
- File IO comes after the model is stable, because it freezes `FORMAT_VERSION` and the migration story.
- Updater is Tauri-only, so it waits until the beta exists (phase 3).
- Browser control depends on a research outcome, so only a spike runs early (see below); the real port is last.

## Per-module checklist

1. Crate API and error type agreed; types exported through ts-rs if the UI sees them.
2. Fixtures captured from the Electron app (inputs and expected outputs) and committed under the crate's `tests/fixtures/`.
3. Parity test green; tolerance documented next to the test.
4. napi-rs binding (if used in Electron) behind a flag; Tauri command added in `archa-api` + shell + adapter.
5. Feature flag on for one release; then remove the TS implementation.
6. Update the feature inventory status.
