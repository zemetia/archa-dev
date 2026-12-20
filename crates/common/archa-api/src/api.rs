use std::path::Path;

use archa_ai::agent::AgentLoop;
use archa_export::{ExportFormat, ExportProgress, QualityPreset};
use archa_imaging::{ChromaKey, RgbaImage};
use archa_models::{Document, DocumentSummary};
use archa_storage::Storage;
use archa_tools::{ToolContext, ToolInfo, ToolRegistry};
use serde_json::Value;

use crate::dto::{AgentRunRequest, DocumentInspection};
use crate::{ApiError, Id, Result};

/// Facade over storage, export, imaging, AI and tools.
pub struct Api {
    storage: Storage,
    tools: ToolRegistry,
}

impl Api {
    /// Opens (and migrates) the database at `db_path`.
    pub fn open(db_path: &Path) -> Result<Self> {
        Ok(Self {
            storage: Storage::open(db_path)?,
            tools: ToolRegistry::with_builtins(),
        })
    }

    pub fn in_memory() -> Result<Self> {
        Ok(Self {
            storage: Storage::in_memory()?,
            tools: ToolRegistry::with_builtins(),
        })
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
    pub fn export_document(
        &self,
        id: &Id,
        format: ExportFormat,
        preset: QualityPreset,
    ) -> Result<Vec<u8>> {
        self.export_document_with_progress(id, format, preset, &mut |_| {})
    }

    /// Exports a stored document, reporting progress (the desktop shell forwards it as `export:progress`).
    pub fn export_document_with_progress(
        &self,
        id: &Id,
        format: ExportFormat,
        preset: QualityPreset,
        on_progress: &mut dyn FnMut(ExportProgress),
    ) -> Result<Vec<u8>> {
        Ok(archa_export::export_with_progress(
            &self.get_document(id)?,
            format,
            preset,
            on_progress,
        )?)
    }

    pub fn export(doc: &Document, format: ExportFormat, preset: QualityPreset) -> Result<Vec<u8>> {
        Ok(archa_export::export(doc, format, preset)?)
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

    /// Runs a tool against a stored document and saves the result.
    pub fn call_tool(&self, doc: &Id, name: &str, input: Value) -> Result<Value> {
        let mut ctx = ToolContext::new(self.get_document(doc)?);
        let out = self.tools.call(name, input, &mut ctx)?;
        self.storage.documents().save(&ctx.document)?;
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
