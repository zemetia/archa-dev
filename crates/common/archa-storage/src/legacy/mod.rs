//! `.archa` documents (the Electron app's format): read, and written atomically, plus the `ARCHA_HOME` scan used by the
//! cutover migration (docs/blueprint/03-migration-phases.md, phase 5).

mod archa_file;
pub mod electron;
mod write;
