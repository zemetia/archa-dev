//! The documents a process has open: opened `.archa` files (read-only originals), documents of the v2 store, and which
//! one is active. Every front end of the same process shares it; a running desktop app owns the live one.

use std::path::{Path, PathBuf};

use archa_core::Id;
use archa_models::{Document, DocumentSource, DocumentSummary, ImportReport};

pub(crate) struct Session {
    pub doc: Document,
    /// Where saving goes: `Store` for v2 documents, `Legacy` while an opened `.archa` has not been saved into the store.
    pub source: DocumentSource,
    /// The `.archa` file it was read from (never written to).
    pub origin: Option<PathBuf>,
    pub modified_at: i64,
    pub dirty: bool,
    pub report: Option<ImportReport>,
}

impl Session {
    pub fn summary(&self) -> DocumentSummary {
        let mut s = self.doc.summary(
            self.source,
            self.origin.as_deref().map(display),
            self.modified_at,
        );
        s.open = true;
        s.dirty = self.dirty;
        s
    }
}

#[derive(Default)]
pub(crate) struct Workspace {
    pub open: Vec<Session>,
    pub active: Option<Id>,
}

impl Workspace {
    pub fn find(&self, id: &Id) -> Option<&Session> {
        self.open.iter().find(|s| s.doc.id() == id)
    }

    pub fn find_mut(&mut self, id: &Id) -> Option<&mut Session> {
        self.open.iter_mut().find(|s| s.doc.id() == id)
    }

    pub fn by_path(&self, path: &Path) -> Option<&Session> {
        let key = canonical(path);
        self.open
            .iter()
            .find(|s| s.origin.as_deref().is_some_and(|o| canonical(o) == key))
    }

    /// Adds (or replaces, by id) a session and makes it the active one.
    pub fn put(&mut self, session: Session) {
        let id = session.doc.id().clone();
        match self.find_mut(&id) {
            Some(slot) => *slot = session,
            None => self.open.push(session),
        }
        self.active = Some(id);
    }
}

/// Absolute path without the `\?\` prefix Windows canonicalisation adds.
pub(crate) fn canonical(path: &Path) -> PathBuf {
    let p = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => p,
    }
}

pub(crate) fn display(path: &Path) -> String {
    canonical(path).display().to_string()
}
