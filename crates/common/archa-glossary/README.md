# archa-glossary

Embedded, Tauri-free glossary crate containing curated **design**, **SVG vector**, and **database** terminology (`data/*.json`, 1,100 entries).

## API

- `Glossary::builtin()` — lazily loads and validates the embedded seed once per process (`&'static Glossary`).
- `Glossary::from_files(&[(&str, &str)])` — parses and validates custom JSON arrays (used by tests).
- `glossary.validate()` — checks unique kebab-case IDs, required non-empty strings, valid domains, `short` length (<= 12 words), URL sources, no self-references, and that every `related` ID exists.
- `glossary.search(query, domain, category, limit)` — ranked token search over `id`, `term`, `aliases`, `tags`, `category`, `subcategory`, `short`, and `definition`.
- `glossary.get(id)` / `glossary.get_many(&[id])` — retrieves full entries by ID.
- `glossary.list(domain)` — returns domains and categories with entry counts.

## Validation

`tests/seed.rs` runs under `cargo test --workspace` and verifies the embedded seed stays valid on every commit and CI run.
