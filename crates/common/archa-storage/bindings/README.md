# bindings

Storage-facing DTOs that the UI needs are defined in `archa-models` / `archa-api` and exported to TypeScript
through `packages/bindings` (`cargo bindings`). This crate adds no types of its own to the UI; the folder is
reserved for storage-only generated artefacts if that ever changes.
