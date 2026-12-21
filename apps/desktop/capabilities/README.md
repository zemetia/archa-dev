# Capabilities (least privilege)

One file per webview. A webview can call only what its file lists.

| File           | Webview   | Gets                                                                                  |
| -------------- | --------- | ------------------------------------------------------------------------------------- |
| `main.json`    | `main`    | The ten app commands in `build.rs` `COMMANDS` and `core:event:allow-listen/unlisten`. |
| `browser.json` | `browser` | Nothing. It renders remote sites; the agent controls it from Rust.                    |

Adding a command: add it to `COMMANDS` in `build.rs`, to `generate_handler!` in `src/lib.rs`, and its
`allow-<name-with-dashes>` permission to the files that need it. The export progress bars live in the main webview,
so there is no separate toast window; if one is added, give it its own file with only `core:event:allow-listen` and
`core:event:allow-unlisten`.

`main.json` targets `webviews`, not `windows`: a capability on a _window_ also reaches child webviews of that window,
and the browser view is a child of the main window.
