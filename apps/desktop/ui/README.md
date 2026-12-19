# apps/desktop/ui

React 19 + Vite + TypeScript + Tailwind v4 + Zustand. Loaded by the Tauri shell one folder up
(`../tauri.conf.json`: `frontendDist: ui/dist`, `devUrl: http://localhost:1420`).

```
src/
├─ app/        entry (main.tsx), App.tsx, router.tsx, providers.tsx, styles.css
├─ features/   one folder per feature: canvas, slides, agent-chat, export, browser, settings
│  └─ <name>/  index.ts (public surface) · components/ · hooks/ · api/ · state/
└─ windows/    window entry points (MainWindow; more as secondary windows appear)
```

Rules

1. A feature owns its components, hooks, api and state. Other features import only from `features/<name>` (its `index.ts`).
2. `api/` is the only place a feature talks to the system, and only via `getPlatform()` from `@archa/platform`.
3. Types that cross into Rust come from `@archa/bindings`; never hand-write them.
4. Shared, feature-agnostic components go to `packages/ui-kit`; shell-level code stays in `app/`.

Commands: `pnpm --filter @archa/desktop-ui dev | build | typecheck`.
