use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use archa_ai::agent::AgentLoop;
use archa_core::{CancelToken, JobId};
use archa_export::{
    ExportFormat, ExportJob, ExportOptions, ExportOutcome, ExportProgress, QualityPreset,
};
use archa_imaging::{ChromaKey, RgbaImage};
use archa_models::Document;
use archa_storage::Storage;
use archa_tools::{
    BrowserControl, NoBrowser, ToolContext, ToolError, ToolInfo, ToolRegistry, ToolScope,
};
use serde_json::Value;

use crate::dto::{AgentRunRequest, ExportDocumentRequest};
use crate::{ApiError, Result};

/// Facade over storage, export, imaging, AI and tools.
pub struct Api {
    pub(crate) storage: Storage,
    pub(crate) data_dir: Option<PathBuf>,
    tools: ToolRegistry,
    pub(crate) browser: Arc<dyn BrowserControl>,
    /// Cancel tokens of the export jobs running right now.
    jobs: Mutex<HashMap<JobId, CancelToken>>,
    /// Open documents and the active one.
    pub(crate) workspace: Mutex<crate::documents::Workspace>,
}

impl Api {
    fn from_storage(storage: Storage, data_dir: Option<PathBuf>) -> Self {
        Self {
            storage,
            data_dir,
            tools: ToolRegistry::with_builtins(),
            browser: NoBrowser::shared(),
            jobs: Mutex::new(HashMap::new()),
            workspace: Mutex::default(),
        }
    }

    /// Opens (and migrates) the database at `db_path`.
    pub fn open(db_path: &Path) -> Result<Self> {
        let dir = db_path.parent().map(Path::to_path_buf);
        Ok(Self::from_storage(Storage::open(db_path)?, dir))
    }

    /// Opens the database inside `dir`, creating the directory if needed.
    pub fn open_in_dir(dir: &Path) -> Result<Self> {
        Ok(Self::from_storage(
            Storage::open_in_dir(dir)?,
            Some(dir.to_path_buf()),
        ))
    }

    /// Opens the database in the shared data directory (`ARCHA_DATA_DIR` or the per-OS default): the same file the
    /// desktop app, the CLI and the MCP server all use.
    pub fn open_default() -> Result<Self> {
        let dir = archa_storage::data_dir::default_data_dir()?;
        Ok(Self::from_storage(Storage::open_in_dir(&dir)?, Some(dir)))
    }

    /// The shared data directory (see [`Api::open_default`]).
    pub fn default_data_dir() -> Result<PathBuf> {
        Ok(archa_storage::data_dir::default_data_dir()?)
    }

    /// Private in-memory database, for tests.
    pub fn in_memory() -> Result<Self> {
        Ok(Self::from_storage(Storage::in_memory()?, None))
    }

    // ---- plugins
    /// Directory where official plugins are installed (`<data_dir>/plugins`).
    pub fn plugins_dir(&self) -> Result<PathBuf> {
        let base = match &self.data_dir {
            Some(dir) => dir.clone(),
            None => Self::default_data_dir()?,
        };
        Ok(base.join("plugins"))
    }

    /// Lists all official plugins and their installation state.
    pub fn list_plugins(
        &self,
        base_url_override: Option<&str>,
    ) -> Result<Vec<crate::PluginStatus>> {
        let base = crate::plugins::resolve_base_url(base_url_override);
        Ok(crate::plugins::list_plugins(&self.plugins_dir()?, &base))
    }

    /// Returns true if a given plugin is installed locally.
    pub fn is_plugin_installed(&self, plugin_id: &str) -> bool {
        self.plugins_dir()
            .is_ok_and(|dir| crate::plugins::is_plugin_installed(&dir, plugin_id))
    }

    /// Installs or updates an official plugin by id with progress, resume, and SHA-256 verification.
    pub fn install_plugin(
        &self,
        plugin_id: &str,
        include_optional: bool,
        base_url_override: Option<&str>,
        on_progress: &mut dyn FnMut(crate::PluginDownloadProgress),
    ) -> Result<crate::PluginStatus> {
        let base = crate::plugins::resolve_base_url(base_url_override);
        let manifest = crate::plugins::builtin_manifests(&base)
            .into_iter()
            .find(|m| m.id == plugin_id)
            .ok_or_else(|| ApiError::NotFound(format!("plugin {plugin_id}")))?;
        let dir = self.plugins_dir()?;
        crate::plugins::install_plugin(&dir, &manifest, include_optional, on_progress)?;
        self.list_plugins(base_url_override)?
            .into_iter()
            .find(|s| s.id == plugin_id)
            .ok_or_else(|| ApiError::NotFound(format!("plugin {plugin_id}")))
    }

    /// Uninstalls a plugin from `<data_dir>/plugins/<plugin_id>/`.
    pub fn uninstall_plugin(&self, plugin_id: &str) -> Result<bool> {
        crate::plugins::uninstall_plugin(&self.plugins_dir()?, plugin_id)
    }

    /// Runs the installed `background-remover` plugin sidecar. Fails with [`ApiError::PluginNotInstalled`]
    /// if the plugin is missing (never auto-installs).
    pub fn remove_background(
        &self,
        req: &crate::RemoveBackgroundRequest,
    ) -> Result<crate::RemoveBackgroundResult> {
        crate::plugins::run_bg_remove_sidecar(&self.plugins_dir()?, req)
    }

    /// Injects the in-app browser (the desktop shell does; CLI and MCP keep "not available") and enables the
    /// `browser_*` agent tools.
    #[must_use]
    pub fn with_browser(mut self, browser: Arc<dyn BrowserControl>) -> Self {
        self.browser = browser;
        self.tools.register_browser_tools();
        self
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
        let origin = self.with_workspace(|w| w.find(&request.id).and_then(|s| s.origin.clone()));
        let resolver = |src: &str| -> std::result::Result<Vec<u8>, String> {
            let Some(ref path) = origin else {
                return Err(format!(
                    "document {} has no .archa file to resolve {src}",
                    request.id
                ));
            };
            archa_storage::legacy::electron::read_asset(path, src).map_err(|e| e.to_string())
        };
        let options = ExportOptions {
            node_ids: request.node_ids.as_deref(),
            quality: request.quality_override,
            asset_dir: None,
            asset_resolver: origin
                .as_ref()
                .map(|_| &resolver as archa_export::AssetResolver<'_>),
            ..ExportOptions::default()
        };
        let job = self.start_job(&request.job_id)?;
        let result = archa_export::export_to_file_with_options(
            &doc,
            request.format,
            request.quality,
            &options,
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
        let bg_installed = self.is_plugin_installed(crate::PLUGIN_ID_BG_REMOVE);
        let mut tools = crate::documents::workspace_tools::list(bg_installed);
        tools.extend(crate::export_tools::list());
        tools.extend(crate::imaging_tools::list());
        tools.extend(self.tools.list());
        tools
    }

    /// Runs a tool. `doc` (id, `.archa` path or name; default the active document) picks the document of a
    /// document-scoped tool. Global tools ignore it and touch no document.
    pub fn call_tool(&self, doc: Option<&str>, name: &str, input: Value) -> Result<Value> {
        if crate::documents::workspace_tools::is_workspace_tool(name) {
            return self.call_workspace_tool(name, &input, doc);
        }
        if crate::export_tools::is_export_tool(name) {
            return self.call_export_tool(name, &input, doc);
        }
        if crate::imaging_tools::is_imaging_tool(name) {
            return self.call_imaging_tool(name, &input, doc);
        }
        let scope = self
            .tools
            .scope_of(name)
            .ok_or_else(|| ToolError::Unknown(name.to_owned()))?;
        if scope == ToolScope::Global {
            let mut ctx = ToolContext::global().with_browser(self.browser.clone());
            return Ok(self.tools.call(name, input, &mut ctx)?);
        }
        let id = self.resolve_document(doc)?;
        self.with_document_tool(&id, |ctx| Ok(self.tools.call(name, input, ctx)?))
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
