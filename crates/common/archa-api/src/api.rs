use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use archa_ai::agent::AgentLoop;
use archa_core::{CancelToken, JobId};
use archa_export::{ExportFormat, ExportJob, ExportOutcome, ExportProgress, QualityPreset};
use archa_imaging::{ChromaKey, RgbaImage};
use archa_models::{Document, DocumentSummary};
use archa_storage::Storage;
use archa_tools::{
    BrowserControl, NoBrowser, ToolContext, ToolError, ToolInfo, ToolRegistry, ToolScope,
};
use serde_json::Value;

use crate::dto::{AgentRunRequest, DocumentInspection, ExportDocumentRequest};
use crate::{ApiError, Id, Result};

/// Facade over storage, export, imaging, AI and tools.
pub struct Api {
    storage: Storage,
    tools: ToolRegistry,
    browser: Arc<dyn BrowserControl>,
    /// Cancel tokens of the export jobs running right now.
    jobs: Mutex<HashMap<JobId, CancelToken>>,
}

impl Api {
    fn from_storage(storage: Storage) -> Self {
        Self {
            storage,
            tools: ToolRegistry::with_builtins(),
            browser: NoBrowser::shared(),
            jobs: Mutex::new(HashMap::new()),
        }
    }

    /// Opens (and migrates) the database at `db_path`.
    pub fn open(db_path: &Path) -> Result<Self> {
        Ok(Self::from_storage(Storage::open(db_path)?))
    }

    /// Opens the database inside `dir`, creating the directory if needed.
    pub fn open_in_dir(dir: &Path) -> Result<Self> {
        Ok(Self::from_storage(Storage::open_in_dir(dir)?))
    }

    /// Opens the database in the shared data directory (`ARCHA_DATA_DIR` or the per-OS default): the same file the
    /// desktop app, the CLI and the MCP server all use.
    pub fn open_default() -> Result<Self> {
        Ok(Self::from_storage(Storage::open_default()?))
    }

    /// The shared data directory (see [`Api::open_default`]).
    pub fn default_data_dir() -> Result<PathBuf> {
        Ok(archa_storage::data_dir::default_data_dir()?)
    }

    /// Private in-memory database, for tests.
    pub fn in_memory() -> Result<Self> {
        Ok(Self::from_storage(Storage::in_memory()?))
    }

    /// Injects the in-app browser (the desktop shell does; CLI and MCP keep "not available") and enables the
    /// `browser_*` agent tools.
    #[must_use]
    pub fn with_browser(mut self, browser: Arc<dyn BrowserControl>) -> Self {
        self.browser = browser;
        self.tools.register_browser_tools();
        self
    }

    // ---- documents
    pub fn create_document(&self, title: &str) -> Result<Document> {
        let doc = Document::new(title);
        doc.validate()?;
        self.storage.documents().save(&doc)?;
        Ok(doc)
    }

    pub fn get_document(&self, id: &Id) -> Result<Document> {
        self.storage
            .documents()
            .get(id)?
            .ok_or_else(|| ApiError::NotFound(id.to_string()))
    }

    pub fn list_documents(&self) -> Result<Vec<DocumentSummary>> {
        Ok(self.storage.documents().list()?)
    }

    pub fn delete_document(&self, id: &Id) -> Result<bool> {
        Ok(self.storage.documents().delete(id)?)
    }

    /// Parses and validates a document from JSON (used by the CLI on files).
    pub fn parse_document(json: &str) -> Result<Document> {
        let doc: Document = serde_json::from_str(json)?;
        doc.validate()?;
        Ok(doc)
    }

    #[must_use]
    pub fn inspect(doc: &Document) -> DocumentInspection {
        let mut all = Vec::new();
        for f in &doc.frames {
            f.walk(&mut all);
        }
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        DocumentInspection {
            id: doc.id.clone(),
            title: doc.title.clone(),
            frames: count(doc.frames.len()),
            slides: count(doc.slides.len()),
            nodes: count(all.len()),
        }
    }

    // ---- export
    /// Exports a stored document to `request.path` (the renderer writes the file) as job `request.job_id`, reporting
    /// progress. The job can be stopped meanwhile with [`Api::cancel_export`].
    pub fn export_document_to_file(
        &self,
        request: &ExportDocumentRequest,
        on_progress: &mut dyn FnMut(ExportProgress),
    ) -> Result<ExportOutcome> {
        let doc = self.get_document(&request.id)?;
        let job = self.start_job(&request.job_id)?;
        let result = archa_export::export_to_file(
            &doc,
            request.format,
            request.quality,
            Path::new(&request.path),
            &job,
            on_progress,
        );
        self.end_job(&request.job_id);
        Ok(result?)
    }

    /// Asks a running export to stop. Returns whether such a job was running.
    pub fn cancel_export(&self, job_id: &JobId) -> bool {
        let jobs = self.jobs.lock().unwrap_or_else(PoisonError::into_inner);
        jobs.get(job_id).is_some_and(|token| {
            token.cancel();
            true
        })
    }

    /// Exports an unsaved document to a file (CLI): no registry, nobody can cancel it.
    pub fn export_to_path(
        doc: &Document,
        format: ExportFormat,
        preset: QualityPreset,
        out: &Path,
    ) -> Result<ExportOutcome> {
        Ok(archa_export::export_to_file(
            doc,
            format,
            preset,
            out,
            &ExportJob::detached(),
            &mut |_| {},
        )?)
    }

    fn start_job(&self, id: &JobId) -> Result<ExportJob> {
        let mut jobs = self.jobs.lock().unwrap_or_else(PoisonError::into_inner);
        if jobs.contains_key(id) {
            return Err(ApiError::JobRunning(id.to_string()));
        }
        let cancel = CancelToken::new();
        jobs.insert(id.clone(), cancel.clone());
        Ok(ExportJob::new(id.clone(), cancel))
    }

    fn end_job(&self, id: &JobId) {
        self.jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
    }

    // ---- imaging
    /// Makes pixels near `key` transparent in a raw RGBA buffer and returns the new buffer.
    pub fn chroma_key(
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        key: [u8; 3],
        tolerance: f32,
    ) -> Result<Vec<u8>> {
        let mut image = RgbaImage::new(width, height, rgba)?;
        ChromaKey {
            key,
            tolerance,
            softness: 0.1,
        }
        .apply(&mut image);
        Ok(image.pixels().to_vec())
    }

    // ---- tools (shared by the in-app agent and the MCP server)
    #[must_use]
    pub fn list_tools(&self) -> Vec<ToolInfo> {
        self.tools.list()
    }

    /// Runs a tool. Document-scoped tools need `doc`: the document is loaded, the tool runs, the result is saved.
    /// Global tools (browser) ignore `doc` and touch no document.
    pub fn call_tool(&self, doc: Option<&Id>, name: &str, input: Value) -> Result<Value> {
        let scope = self
            .tools
            .scope_of(name)
            .ok_or_else(|| ToolError::Unknown(name.to_owned()))?;
        if scope == ToolScope::Global {
            let mut ctx = ToolContext::global().with_browser(self.browser.clone());
            return Ok(self.tools.call(name, input, &mut ctx)?);
        }
        let id = doc.ok_or(ToolError::NeedsDocument)?;
        let mut ctx = ToolContext::new(self.get_document(id)?).with_browser(self.browser.clone());
        let out = self.tools.call(name, input, &mut ctx)?;
        if let Some(document) = &ctx.document {
            self.storage.documents().save(document)?;
        }
        Ok(out)
    }

    // ---- agent
    /// Starts an agent run. The loop driver lands in migration phase 2 (docs/blueprint/04-porting-order.md).
    #[allow(clippy::unused_self)] // will use self once the loop driver lands
    pub fn run_agent(&self, request: &AgentRunRequest) -> Result<String> {
        let _policy = AgentLoop::default();
        let _ = request;
        Err(archa_ai::AiError::NotImplemented.into())
    }
}
