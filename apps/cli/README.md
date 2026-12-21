# archa-cli

Binary `archa`. A thin clap front end over `archa-api` (and `archa-mcp` for `archa mcp serve`).
Contains no business logic: parse arguments, call the API, print, set the exit code.

```text
archa doc inspect <file.json>             # counts of frames, slides, nodes
archa doc validate <file.json>            # exit 0 when valid
archa export <file.json> --format pdf|svg|png --out <path> [--quality draft|standard|print]   # prints "wrote <path> (<n> bytes)"
archa agent run "<prompt>" [--model <id>] # not implemented yet
archa mcp serve                           # MCP over stdio, same database as the desktop app
archa --data-dir <dir> ...                # default: $ARCHA_DATA_DIR, else %APPDATA%\ArchaDev\v2 (per-OS)
```

Run from the repo: `cargo run -p archa-cli -- doc inspect path/to/doc.json`.
The Electron app's `archa` CLI keeps shipping until the cutover, phase 5 (docs/blueprint/03-migration-phases.md).
