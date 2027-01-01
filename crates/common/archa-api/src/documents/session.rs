//! The documents a process has open: documents backed by a `.archa` file, documents of the v2 store, and which
//! one is active. Every front end of the same process shares it; a running desktop app owns the live one.

use std::path::{Path, PathBuf};

use archa_core::Id;
use archa_models::{Document, DocumentSource, DocumentSummary, ImportReport, Op};

pub(crate) const MAX_HISTORY: usize = 200;

pub(crate) struct Session {
    pub doc: Document,
    /// Where saving goes: `Store` for v2 documents, `Legacy` while an opened `.archa` has not been saved into the store.
    pub source: DocumentSource,
    /// The `.archa` file the document lives in (read from, and written back to on save).
    pub origin: Option<PathBuf>,
    pub modified_at: i64,
    pub dirty: bool,
    pub report: Option<ImportReport>,
    pub revision: u64,
    pub undo_stack: Vec<Vec<Op>>,
    pub redo_stack: Vec<Vec<Op>>,
}

impl Session {
    pub fn push_undo(&mut self, inverse: Vec<Op>) {
        if inverse.is_empty() {
            return;
        }
        self.undo_stack.push(inverse);
        if self.undo_stack.len() > MAX_HISTORY {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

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

/// Absolute path without the `\\?\` or `\\?\UNC\` prefix Windows canonicalisation adds.
pub(crate) fn canonical(path: &Path) -> PathBuf {
    let p = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    strip_verbatim_prefix(&p)
}

fn strip_verbatim_prefix(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p.to_path_buf()
    }
}

pub(crate) fn display(path: &Path) -> String {
    canonical(path).display().to_string()
}

#[cfg(test)]
mod tests {
    use super::strip_verbatim_prefix;
    use std::path::Path;

    #[test]
    fn strips_windows_verbatim_drive_prefix() {
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"\\?\C:\Users\dev\deck.archa")),
            Path::new(r"C:\Users\dev\deck.archa")
        );
    }

    #[test]
    fn strips_windows_verbatim_unc_prefix() {
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"\\?\UNC\server\share\deck.archa")),
            Path::new(r"\\server\share\deck.archa")
        );
    }

    #[test]
    fn leaves_normal_paths_unchanged() {
        assert_eq!(
            strip_verbatim_prefix(Path::new("/tmp/deck.archa")),
            Path::new("/tmp/deck.archa")
        );
        assert_eq!(
            strip_verbatim_prefix(Path::new(r"C:\Users\dev\deck.archa")),
            Path::new(r"C:\Users\dev\deck.archa")
        );
    }
}
