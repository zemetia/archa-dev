//! Readers for data written by the Electron app: `.archa` documents (read-only) and the `ARCHA_HOME` scan used by the
//! cutover migration (docs/blueprint/03-migration-phases.md, phase 5).

mod archa_file;
pub mod electron;
