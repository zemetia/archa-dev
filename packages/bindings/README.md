# @archa/bindings

Types for everything that crosses the Rust/TypeScript boundary, **generated from Rust** with ts-rs.

```bash
pnpm bindings        # = cargo test export_bindings, then rewrites src/index.ts
```

- Edit the Rust type (`#[derive(TS)] #[ts(export)]` in `archa-core`, `archa-models`, `archa-api`), never `src/generated/`.
- Generated files are committed so the UI builds without a Rust toolchain. CI regenerates and fails on drift.
