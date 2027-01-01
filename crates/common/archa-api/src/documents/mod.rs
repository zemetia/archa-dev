//! Documents and the workspace: what is open, what is stored, opening and saving `.archa` files (the Electron app's
//! format), saving into the v2 store.

mod session;
mod state;
pub(crate) mod workspace_tools;

use std::path::{Path, PathBuf};

use archa_core::Id;
use archa_models::{Document, DocumentSource, DocumentSummary, Op, apply_ops};
use archa_storage::legacy::electron;
use serde_json::Value;

use crate::dto::{AppliedOps, DocumentState, OpenedDocument};
use crate::{Api, ApiError, Result};
pub(crate) use session::Workspace;
pub(crate) use session::canonical as canonical_path;
use session::{Session, canonical, display};

const RECENT_KEY: &str = "legacy.recent";
const RECENT_MAX: usize = 20;

impl Api {
    /// A new empty document in the v2 store; it becomes the active one.
    pub fn create_document(&self, title: &str) -> Result<Document> {
        let doc = Document::new(title);
        doc.validate()?;
        self.storage.documents().save(&doc)?;
        let modified_at = now();
        self.with_workspace(|w| {
            w.put(Session {
                doc: doc.clone(),
                source: DocumentSource::Store,
                origin: None,
                modified_at,
                dirty: false,
                report: None,
                revision: 0,
                undo_stack: Vec::new(),
                redo_stack: Vec::new(),
            });
        });
        Ok(doc)
    }

    /// The open copy of a document if there is one, else the stored one.
    pub fn get_document(&self, id: &Id) -> Result<Document> {
        if let Some(doc) = self.with_workspace(|w| w.find(id).map(|s| s.doc.clone())) {
            return Ok(doc);
        }
        self.storage
            .documents()
            .get(id)?
            .ok_or_else(|| ApiError::NotFound(id.to_string()))
    }

    /// Open documents first, then stored ones, then recently opened `.archa` files that are still on disk.
    pub fn list_documents(&self) -> Result<Vec<DocumentSummary>> {
        let mut out =
            self.with_workspace(|w| w.open.iter().map(Session::summary).collect::<Vec<_>>());
        let mut seen: Vec<Id> = out.iter().map(|s| s.id.clone()).collect();
        for s in self.storage.documents().list()? {
            if !seen.contains(&s.id) {
                seen.push(s.id.clone());
                out.push(s);
            }
        }
        for path in self.recent_files()? {
            let known = self.with_workspace(|w| w.by_path(&path).is_some());
            if known {
                continue;
            }
            if let Ok((peek, modified_at)) = electron::peek_file(&path)
                && !seen.contains(&peek.id)
            {
                seen.push(peek.id.clone());
                out.push(DocumentSummary {
                    id: peek.id,
                    name: peek.name,
                    source: DocumentSource::Legacy,
                    path: Some(display(&path)),
                    pages: u32::try_from(peek.pages).unwrap_or(u32::MAX),
                    open: false,
                    dirty: false,
                    modified_at,
                });
            }
        }
        Ok(out)
    }

    /// `.archa` files of a project folder (`<folder>/.design/*.archa`), newest first. Reads headers only.
    #[must_use]
    pub fn list_project_files(&self, folder: &Path) -> Vec<DocumentSummary> {
        electron::project_files(folder)
            .into_iter()
            .filter_map(|(path, _)| {
                let (peek, modified_at) = electron::peek_file(&path).ok()?;
                let open = self.with_workspace(|w| w.by_path(&path).is_some());
                Some(DocumentSummary {
                    id: peek.id,
                    name: peek.name,
                    source: DocumentSource::Legacy,
                    path: Some(display(&path)),
                    pages: u32::try_from(peek.pages).unwrap_or(u32::MAX),
                    open,
                    dirty: false,
                    modified_at,
                })
            })
            .collect()
    }

    pub fn delete_document(&self, id: &Id) -> Result<bool> {
        let removed = self.storage.documents().delete(id)?;
        self.with_workspace(|w| {
            w.open.retain(|s| s.doc.id() != id);
            if w.active.as_ref() == Some(id) {
                w.active = w.open.last().map(|s| s.doc.id().clone());
            }
        });
        Ok(removed)
    }

    /// Opens a document and makes it active: an existing `.archa` file (later saves write it back), or the id /
    /// name of a stored document. Opening the same file again returns the session already open.
    pub fn open_document(&self, reference: &str) -> Result<OpenedDocument> {
        let path = PathBuf::from(reference);
        if path.is_file() {
            return self.open_file(&path);
        }
        if looks_like_file(reference) {
            return Err(ApiError::NotFound(reference.to_owned()));
        }
        let id = self.resolve_document(Some(reference))?;
        self.with_workspace(|w| {
            if w.find(&id).is_some() {
                w.active = Some(id.clone());
            }
        });
        if let Some(summary) =
            self.with_workspace(|w| w.find(&id).map(|s| (s.summary(), s.report.clone())))
        {
            return Ok(OpenedDocument {
                summary: summary.0,
                report: summary.1,
            });
        }
        let doc = self
            .storage
            .documents()
            .get(&id)?
            .ok_or_else(|| ApiError::NotFound(reference.to_owned()))?;
        let session = Session {
            doc,
            source: DocumentSource::Store,
            origin: None,
            modified_at: now(),
            dirty: false,
            report: None,
            revision: 0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };
        let summary = session.summary();
        self.with_workspace(|w| w.put(session));
        Ok(OpenedDocument {
            summary,
            report: None,
        })
    }

    fn open_file(&self, path: &Path) -> Result<OpenedDocument> {
        if let Some(found) = self.with_workspace(|w| {
            let s = w.by_path(path)?;
            let found = (s.doc.id().clone(), s.summary(), s.report.clone());
            Some(found)
        }) {
            self.with_workspace(|w| w.active = Some(found.0));
            return Ok(OpenedDocument {
                summary: found.1,
                report: found.2,
            });
        }
        let mut legacy = electron::open(path)?;
        // Another open or stored document with this id (e.g. a previously imported copy): give the newcomer a fresh id
        // so re-opening a `.archa` never hides or overwrites a stored copy.
        let id_in_use = self.with_workspace(|w| w.find(legacy.document.id()).is_some())
            || self
                .storage
                .documents()
                .get(legacy.document.id())?
                .is_some();
        if id_in_use {
            legacy.document.meta.id = Id::new();
        }
        let origin = canonical(path);
        let session = Session {
            doc: legacy.document,
            source: DocumentSource::Legacy,
            origin: Some(origin.clone()),
            modified_at: legacy.modified_at,
            dirty: false,
            report: Some(legacy.report),
            revision: 0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };
        let opened = OpenedDocument {
            summary: session.summary(),
            report: session.report.clone(),
        };
        self.with_workspace(|w| w.put(session));
        self.remember_recent(&origin)?;
        Ok(opened)
    }

    /// Finds a document by id, `.archa` path or (case-insensitive) name among the open and stored ones. `None` is the
    /// active document.
    pub fn resolve_document(&self, reference: Option<&str>) -> Result<Id> {
        let Some(reference) = reference.map(str::trim).filter(|r| !r.is_empty()) else {
            return self.with_workspace(|w| w.active.clone()).ok_or_else(|| {
                ApiError::NotFound("no active document: open_document or new_document first".into())
            });
        };
        if let Ok(id) = Id::parse(reference) {
            let known = self.with_workspace(|w| w.find(&id).is_some())
                || self.storage.documents().get(&id)?.is_some();
            if known {
                return Ok(id);
            }
        }
        if let Some(id) =
            self.with_workspace(|w| w.by_path(Path::new(reference)).map(|s| s.doc.id().clone()))
        {
            return Ok(id);
        }
        let wanted = reference.to_lowercase();
        let mut matches: Vec<Id> = self.with_workspace(|w| {
            w.open
                .iter()
                .filter(|s| s.doc.name().to_lowercase() == wanted)
                .map(|s| s.doc.id().clone())
                .collect()
        });
        if matches.is_empty() {
            matches = self
                .storage
                .documents()
                .list()?
                .into_iter()
                .filter(|s| s.name.to_lowercase() == wanted)
                .map(|s| s.id)
                .collect();
        }
        match matches.as_slice() {
            [one] => Ok(one.clone()),
            [] => Err(ApiError::NotFound(reference.to_owned())),
            _ => Err(ApiError::Ambiguous(reference.to_owned())),
        }
    }

    /// Overview of a document (`None`: the active one).
    pub fn get_state(&self, doc: Option<&str>) -> Result<DocumentState> {
        let id = self.resolve_document(doc)?;
        self.ensure_open(&id)?;
        self.with_workspace(|w| state::build(w, &id))
            .ok_or_else(|| ApiError::NotFound(id.to_string()))
    }

    /// Saves a document. With `path` (first save, Save As) it writes a `.archa` file there (the extension is added when
    /// missing) and the document becomes backed by that file; without `path` an opened `.archa` file is written back in
    /// place, and a document that has no file goes into the v2 store.
    pub fn save_document(&self, doc: Option<&str>, path: Option<&str>) -> Result<DocumentSummary> {
        let id = self.resolve_document(doc)?;
        self.ensure_open(&id)?;
        let requested = path.map(str::trim).filter(|p| !p.is_empty());
        let origin = self.with_workspace(|w| w.find(&id).and_then(|s| s.origin.clone()));
        match (requested, origin) {
            (Some(path), _) => {
                let target = archa_storage::legacy::electron::normalize_target(path)?;
                self.save_to_file(&id, &target, true)
            }
            (None, Some(origin)) => self.save_to_file(&id, &origin, false),
            (None, None) => self.save_to_store(&id),
        }
    }

    /// Snapshots, writes to SQLite, and clears `dirty` inside the workspace lock so a concurrent edit can never be
    /// overwritten by a stale snapshot or falsely marked clean.
    fn save_to_store(&self, id: &Id) -> Result<DocumentSummary> {
        let modified_at = now();
        self.with_workspace(|w| {
            let s = w
                .find_mut(id)
                .ok_or_else(|| ApiError::NotFound(id.to_string()))?;
            let snapshot = s.doc.clone();
            let base_revision = s.revision;
            self.storage.documents().save(&snapshot)?;
            debug_assert_eq!(s.revision, base_revision);
            s.source = DocumentSource::Store;
            s.dirty = false;
            s.modified_at = modified_at;
            Ok(s.summary())
        })
    }

    /// Writes the document to `target` without holding the workspace lock during disk work. Edits that land while the
    /// file is written keep the document dirty. A store document moves into the file (its stored copy is removed once the
    /// file is safely on disk).
    fn save_to_file(&self, id: &Id, target: &Path, rename: bool) -> Result<DocumentSummary> {
        use archa_storage::legacy::electron;
        let (mut snapshot, origin, base_revision, was_store) = self.with_workspace(|w| {
            if let Some(other) = w.by_path(target).filter(|o| o.doc.id() != id) {
                return Err(ApiError::Conflict(format!(
                    "{} is already open as \"{}\"; close that tab first or pick another file",
                    target.display(),
                    other.doc.name()
                )));
            }
            let s = w
                .find(id)
                .ok_or_else(|| ApiError::NotFound(id.to_string()))?;
            Ok((
                s.doc.clone(),
                s.origin.clone(),
                s.revision,
                s.source == DocumentSource::Store,
            ))
        })?;
        // As in v1: a document still called "Untitled" takes the name of the file it is saved as.
        let renamed = rename
            .then(|| snapshot.name() == "Untitled")
            .filter(|untitled| *untitled)
            .and(target.file_stem())
            .map(|stem| stem.to_string_lossy().into_owned());
        if let Some(name) = &renamed {
            snapshot.meta.name.clone_from(name);
        }
        if let Some(from) = origin
            .as_deref()
            .filter(|o| canonical(o) != canonical(target))
        {
            electron::copy_data_dir(from, target)?;
        }
        electron::save_file(target, &snapshot)?;

        let modified_at = now();
        let summary = self.with_workspace(|w| {
            let s = w
                .find_mut(id)
                .ok_or_else(|| ApiError::NotFound(id.to_string()))?;
            if let Some(name) = renamed.filter(|_| s.doc.name() == "Untitled") {
                s.doc.meta.name = name;
            }
            s.origin = Some(canonical(target));
            s.source = DocumentSource::Legacy;
            s.dirty = s.revision != base_revision;
            s.modified_at = modified_at;
            Ok::<_, ApiError>(s.summary())
        })?;
        if was_store {
            // The file now owns the document; a failure here only leaves a stale stored copy behind.
            let _ = self.storage.documents().delete(id);
        }
        self.remember_recent(&canonical(target))?;
        Ok(summary)
    }

    /// Bytes of an `asset:` image of an opened `.archa` document (looked up beside the original file).
    pub fn read_asset(&self, doc: &Id, src: &str) -> Result<Vec<u8>> {
        let origin = self
            .with_workspace(|w| w.find(doc).and_then(|s| s.origin.clone()))
            .ok_or_else(|| {
                ApiError::NotFound(format!("{doc} has no .archa file to read assets from"))
            })?;
        Ok(electron::read_asset(&origin, src)?)
    }

    /// Loads a stored document into the workspace if it is not there yet.
    pub(crate) fn ensure_open(&self, id: &Id) -> Result<()> {
        if self.with_workspace(|w| w.find(id).is_some()) {
            return Ok(());
        }
        let doc = self
            .storage
            .documents()
            .get(id)?
            .ok_or_else(|| ApiError::NotFound(id.to_string()))?;
        self.with_workspace(|w| {
            let active = w.active.clone();
            w.put(Session {
                doc,
                source: DocumentSource::Store,
                origin: None,
                modified_at: now(),
                dirty: false,
                report: None,
                revision: 0,
                undo_stack: Vec::new(),
                redo_stack: Vec::new(),
            });
            w.active = active.or_else(|| Some(id.clone()));
        });
        Ok(())
    }

    /// Applies canvas operations atomically to an open document, updates undo/redo history, and persists store docs.
    /// Persistence happens inside the workspace lock *before* mutating session state so a save failure (e.g. full disk)
    /// leaves Rust memory and undo/redo history completely unchanged and concurrent writers cannot reorder saves.
    pub fn apply_ops(&self, id: &Id, ops: &[Op]) -> Result<AppliedOps> {
        self.ensure_open(id)?;
        let (revision, touched, dirty) = self.with_workspace(|w| {
            let s = w
                .find_mut(id)
                .ok_or_else(|| ApiError::NotFound(id.to_string()))?;
            let mut next = s.doc.clone();
            let res = apply_ops(&mut next, ops)?;
            if s.source == DocumentSource::Store {
                self.storage.documents().save(&next)?;
            }
            s.doc = next;
            s.revision = s.revision.saturating_add(1);
            s.modified_at = now();
            s.dirty = s.source != DocumentSource::Store;
            s.push_undo(res.inverse);
            Ok::<_, ApiError>((s.revision, res.touched, s.dirty))
        })?;
        Ok(AppliedOps {
            doc_id: id.clone(),
            revision,
            ops: ops.to_vec(),
            touched,
            dirty,
        })
    }

    /// Undoes the last mutation on an open document. Returns `None` when the undo stack is empty.
    /// Saves inside the workspace lock before mutating session state so a save failure never diverges memory and disk.
    pub fn undo_document(&self, id: &Id) -> Result<Option<AppliedOps>> {
        self.ensure_open(id)?;
        let outcome = self.with_workspace(|w| {
            let s = w
                .find_mut(id)
                .ok_or_else(|| ApiError::NotFound(id.to_string()))?;
            let Some(inv) = s.undo_stack.last().cloned() else {
                return Ok::<_, ApiError>(None);
            };
            let mut next = s.doc.clone();
            let res = apply_ops(&mut next, &inv)?;
            if s.source == DocumentSource::Store {
                self.storage.documents().save(&next)?;
            }
            let _ = s.undo_stack.pop();
            s.redo_stack.push(res.inverse);
            s.doc = next;
            s.revision = s.revision.saturating_add(1);
            s.modified_at = now();
            s.dirty = s.source != DocumentSource::Store;
            Ok(Some((s.revision, inv, res.touched, s.dirty)))
        })?;
        let Some((revision, ops, touched, dirty)) = outcome else {
            return Ok(None);
        };
        Ok(Some(AppliedOps {
            doc_id: id.clone(),
            revision,
            ops,
            touched,
            dirty,
        }))
    }

    /// Redoes the last undone mutation on an open document. Returns `None` when the redo stack is empty.
    /// Saves inside the workspace lock before mutating session state so a save failure never diverges memory and disk.
    pub fn redo_document(&self, id: &Id) -> Result<Option<AppliedOps>> {
        self.ensure_open(id)?;
        let outcome = self.with_workspace(|w| {
            let s = w
                .find_mut(id)
                .ok_or_else(|| ApiError::NotFound(id.to_string()))?;
            let Some(redo_ops) = s.redo_stack.last().cloned() else {
                return Ok::<_, ApiError>(None);
            };
            let mut next = s.doc.clone();
            let res = apply_ops(&mut next, &redo_ops)?;
            if s.source == DocumentSource::Store {
                self.storage.documents().save(&next)?;
            }
            let _ = s.redo_stack.pop();
            s.undo_stack.push(res.inverse);
            s.doc = next;
            s.revision = s.revision.saturating_add(1);
            s.modified_at = now();
            s.dirty = s.source != DocumentSource::Store;
            Ok(Some((s.revision, redo_ops, res.touched, s.dirty)))
        })?;
        let Some((revision, ops, touched, dirty)) = outcome else {
            return Ok(None);
        };
        Ok(Some(AppliedOps {
            doc_id: id.clone(),
            revision,
            ops,
            touched,
            dirty,
        }))
    }

    /// Renames an open (or stored) document and persists store documents immediately inside the workspace lock.
    pub fn rename_document(&self, id: &Id, name: &str) -> Result<DocumentSummary> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(archa_models::ModelError::EmptyName.into());
        }
        self.ensure_open(id)?;
        self.with_workspace(|w| {
            let s = w
                .find_mut(id)
                .ok_or_else(|| ApiError::NotFound(id.to_string()))?;
            let mut next = s.doc.clone();
            trimmed.clone_into(&mut next.meta.name);
            if s.source == DocumentSource::Store {
                self.storage.documents().save(&next)?;
            }
            s.doc.meta.name = next.meta.name;
            s.revision = s.revision.saturating_add(1);
            s.modified_at = now();
            s.dirty = s.source != DocumentSource::Store;
            Ok(s.summary())
        })
    }

    /// Runs a document-scoped tool on a snapshot of the open copy *outside* the workspace lock so slow I/O,
    /// remote image fetches, and WebView2 CDP calls never hold the global mutex or deadlock with the UI thread.
    /// Commits mutations with an optimistic `base_revision` check and automatically retries once against a fresh
    /// snapshot if the document changed concurrently; if it still conflicts on the retry, returns
    /// [`ApiError::Conflict`] (code `"conflict"`, retryable by UI/MCP). Store documents are saved right before
    /// updating session state so a save failure leaves memory and disk consistent.
    pub(crate) fn with_document_tool(
        &self,
        id: &Id,
        mut run: impl FnMut(&mut archa_tools::ToolContext) -> Result<Value>,
    ) -> Result<Value> {
        const MAX_ATTEMPTS: usize = 2;
        self.ensure_open(id)?;
        for attempt in 0..MAX_ATTEMPTS {
            let (before, base_revision) = self.with_workspace(|w| {
                let s = w
                    .find(id)
                    .ok_or_else(|| ApiError::NotFound(id.to_string()))?;
                Ok::<_, ApiError>((s.doc.clone(), s.revision))
            })?;
            let mut ctx =
                archa_tools::ToolContext::new(before.clone()).with_browser(self.browser.clone());
            let out = run(&mut ctx)?;
            let inverse = ctx.inverse_ops;
            let Some(after) = ctx.document else {
                return Ok(out);
            };
            if after == before {
                return Ok(out);
            }
            let committed = self.with_workspace(|w| {
                let s = w
                    .find_mut(id)
                    .ok_or_else(|| ApiError::NotFound(id.to_string()))?;
                if s.revision != base_revision {
                    return Ok::<_, ApiError>(Err(s.revision));
                }
                if s.source == DocumentSource::Store {
                    self.storage.documents().save(&after)?;
                }
                s.dirty = s.source != DocumentSource::Store;
                s.revision = s.revision.saturating_add(1);
                s.modified_at = now();
                if !inverse.is_empty() {
                    s.push_undo(inverse);
                }
                s.doc = after;
                Ok(Ok(out))
            })?;
            match committed {
                Ok(result) => return Ok(result),
                Err(current_revision) if attempt + 1 < MAX_ATTEMPTS => {
                    tracing::debug!(
                        doc = %id,
                        base_revision,
                        current_revision,
                        "document changed while tool ran; retrying once with fresh snapshot"
                    );
                }
                Err(current_revision) => {
                    return Err(ApiError::Conflict(format!(
                        "document {id} changed while tool was running (base revision {base_revision}, current revision {current_revision}); please retry"
                    )));
                }
            }
        }
        unreachable!("loop returns on success or final conflict")
    }

    pub(crate) fn with_workspace<T>(&self, f: impl FnOnce(&mut Workspace) -> T) -> T {
        let mut w = self
            .workspace
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&mut w)
    }

    fn recent_files(&self) -> Result<Vec<PathBuf>> {
        let raw = self.storage.settings().get(RECENT_KEY)?;
        let list: Vec<String> = raw
            .and_then(|r| serde_json::from_str(&r).ok())
            .unwrap_or_default();
        Ok(list
            .into_iter()
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .collect())
    }

    fn remember_recent(&self, path: &Path) -> Result<()> {
        let mut list: Vec<String> = self.recent_files()?.iter().map(|p| display(p)).collect();
        let here = display(path);
        list.retain(|p| *p != here);
        list.insert(0, here);
        list.truncate(RECENT_MAX);
        self.storage
            .settings()
            .set(RECENT_KEY, &serde_json::to_string(&list)?)?;
        Ok(())
    }

    /// Parses and validates a document from JSON (used by the CLI on files).
    pub fn parse_document(json: &str) -> Result<Document> {
        let doc: Document = serde_json::from_str(json)?;
        doc.validate()?;
        Ok(doc)
    }

    /// Summary counts used by the CLI's `inspect`.
    #[must_use]
    pub fn inspect(doc: &Document) -> crate::dto::DocumentInspection {
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        crate::dto::DocumentInspection {
            id: doc.id().clone(),
            name: doc.name().to_owned(),
            pages: count(doc.pages.len()),
            frames: count(doc.frames().len()),
            nodes: count(doc.nodes.len()),
        }
    }
}

fn looks_like_file(reference: &str) -> bool {
    Path::new(reference)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("archa"))
        || reference.contains(['\\', '/'])
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}
