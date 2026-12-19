# @archa/platform

The **platform adapter**: one interface (`PlatformAdapter`) for every system call the UI makes: documents,
files/dialogs, export, in-app browser, notifications, updater, agent.

| Adapter          | When                               | Notes                                              |
| ---------------- | ---------------------------------- | -------------------------------------------------- |
| `electron.ts`    | UI inside the current Electron app | wraps `window.archa` (preload)                     |
| `tauri.ts`       | UI inside the Tauri shell          | wraps `invoke(...)` of `apps/desktop/src/commands` |
| `unsupported.ts` | browser tab / tests                | every call throws `UnsupportedError`               |

Rules: features import `getPlatform()` only; never `window.archa`, `@tauri-apps/api` or `electron`.
When a capability has no implementation yet it throws `UnsupportedError`, so gaps are loud, not silent.
