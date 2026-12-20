# archa-cli

Binary `archa`. A thin clap front end over `archa-api` (and `archa-mcp` for `archa mcp serve`).
Contains no business logic: parse arguments, call the API, print, set the exit code.

```text
archa doc inspect <file.json>             # counts of frames, slides, nodes
archa doc validate <file.json>            # exit 0 when valid
archa export <file.json> --format pdf|svg|png --out <path> [--quality draft|standard|print]
archa agent run "<prompt>" [--model <id>] # not implemented yet
archa mcp serve                           # MCP over stdio, in-memory store for now
```

Run from the repo: `cargo run -p archa-cli -- doc inspect path/to/doc.json`.
The Electron app's `archa` CLI keeps shipping until the cutover, phase 5 (docs/blueprint/03-migration-phases.md).
