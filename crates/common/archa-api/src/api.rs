use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use archa_ai::agent::{
    AdapterId, AdapterInfo, AgentCliRequest, AgentEvent, ChatMessage, ChatStore, CliRunConfig,
    CliRunOutcome, DEFAULT_WAIT_TIMEOUT, DelegateRequest, McpRunConfig, MemoryEntry, MemoryStore,
    ModelCatalog, OrchestraHub, OrchestraWorker, TellWorkerResult, WaitWorkersResult, find_mcp_bin,
    list_adapters, model_catalog, model_catalog_for_run, probe_adapters, resolve_cli_request,
    resolve_selection, spawn_and_stream, spawn_and_stream_cancellable,
};
use archa_ai::providers::Capability;
use archa_ai::providers::store::{
    ProviderModelsResult, ProviderStore, ProviderTestResult, ProvidersOverview,
};
use archa_ai::{
    ChatRequest, DecisionRequest, DecisionResponse, ImageRequest, ImageResponse, LlmResponse,
    Message,
};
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
use std::time::Duration;

use crate::dto::{AgentRunRequest, ExportDocumentRequest};
use crate::{ApiError, Result};

/// Injectable worker execution function for [`Api::orchestra_delegate`] (used in hermetic tests).
pub type WorkerRunner = dyn Fn(&str, &str) -> std::result::Result<String, String> + Send + Sync;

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
    /// Model API settings, key vault (OS credential store), and catalog cache.
    pub(crate) providers: ProviderStore,
    /// Agent CLI runs in flight (stoppable by run id).
    agent_runs: crate::agent_runs::AgentRuns,
    /// Persistent chat thread store.
    pub(crate) chat_store: ChatStore,
    /// Persistent agent memory store (`remember` / `forget` / `recall`).
    pub(crate) memory_store: MemoryStore,
    /// Isolated agent CLI login profiles (`profiles/accounts.json`).
    pub(crate) accounts: archa_ai::agent::AccountManager,
    /// Orchestrate mode worker delegation hub (`delegate` / `wait_workers` / `tell_worker`).
    pub(crate) orchestra: OrchestraHub,
    /// Optional injected worker runner so tests never spawn real agent CLIs.
    worker_runner: Option<Arc<WorkerRunner>>,
    /// Built-in skills directory (`resource_dir()/skills` in packaged builds, repo `skills/` in debug builds).
    pub(crate) builtin_skills_dir: Option<PathBuf>,
    /// Video AI projects and export sessions.
    pub(crate) video: crate::video::VideoRuntime,
    /// The asset library (`<data dir>/assets`).
    pub(crate) assets: crate::assets::AssetRuntime,
}

impl Api {
    fn from_storage(storage: Storage, data_dir: Option<PathBuf>) -> Result<Self> {
        let providers = ProviderStore::open(data_dir.as_deref());
        let chat_store = ChatStore::open(data_dir.as_deref());
        let memory_store = MemoryStore::open(data_dir.as_deref());
        let accounts = archa_ai::agent::AccountManager::open_default(data_dir.as_deref());
        let video = crate::video::VideoRuntime::open(data_dir.as_deref());
        let assets = crate::assets::AssetRuntime::open(data_dir.as_deref())?;
        Ok(Self {
            storage,
            data_dir,
            tools: ToolRegistry::with_builtins(),
            browser: NoBrowser::shared(),
            jobs: Mutex::new(HashMap::new()),
            workspace: Mutex::default(),
            providers,
            agent_runs: crate::agent_runs::AgentRuns::default(),
            chat_store,
            memory_store,
            accounts,
            orchestra: OrchestraHub::new(),
            worker_runner: None,
            builtin_skills_dir: crate::skills::default_dev_skills_dir(),
            video,
            assets,
        })
    }

    /// Sets the directory containing bundled built-in skills (e.g. Tauri `resource_dir()/skills`).
    #[must_use]
    pub fn with_builtin_skills_dir(mut self, dir: PathBuf) -> Self {
        self.builtin_skills_dir = Some(dir);
        self
    }

    /// Injects a custom worker runner for [`Api::orchestra_delegate`] (for hermetic tests).
    #[must_use]
    pub fn with_worker_runner(mut self, runner: Arc<WorkerRunner>) -> Self {
        self.worker_runner = Some(runner);
        self
    }

    /// Removes stale orphaned per-run MCP config JSON files from `<temp_dir>/archadev-mcp`.
    pub fn cleanup_orphan_mcp_configs() {
        let dir = archa_ai::agent::mcp_temp_dir();
        archa_ai::agent::cleanup_orphan_mcp_configs(&dir);
    }

    /// Opens (and migrates) the database at `db_path`.
    pub fn open(db_path: &Path) -> Result<Self> {
        let dir = db_path.parent().map(Path::to_path_buf);
        Self::from_storage(Storage::open(db_path)?, dir)
    }

    /// Opens the database inside `dir`, creating the directory if needed.
    pub fn open_in_dir(dir: &Path) -> Result<Self> {
        Self::from_storage(Storage::open_in_dir(dir)?, Some(dir.to_path_buf()))
    }

    /// Opens the database in the shared data directory (`ARCHA_DATA_DIR` or the per-OS default): the same file the
    /// desktop app, the CLI and the MCP server all use.
    pub fn open_default() -> Result<Self> {
        let dir = archa_storage::data_dir::default_data_dir()?;
        Self::from_storage(Storage::open_in_dir(&dir)?, Some(dir))
    }

    /// The shared data directory (see [`Api::open_default`]).
    pub fn default_data_dir() -> Result<PathBuf> {
        Ok(archa_storage::data_dir::default_data_dir()?)
    }

    /// Private in-memory database, for tests.
    pub fn in_memory() -> Result<Self> {
        Self::from_storage(Storage::in_memory()?, None)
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
    pub fn list_plugins(&self) -> Result<Vec<crate::PluginStatus>> {
        let base = crate::plugins::resolve_base_url();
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
        on_progress: &mut dyn FnMut(crate::PluginDownloadProgress),
    ) -> Result<crate::PluginStatus> {
        let base = crate::plugins::resolve_base_url();
        let manifest = crate::plugins::builtin_manifests(&base)
            .into_iter()
            .find(|m| m.id == plugin_id)
            .ok_or_else(|| ApiError::NotFound(format!("plugin {plugin_id}")))?;
        let dir = self.plugins_dir()?;
        crate::plugins::install_plugin(&dir, &manifest, include_optional, on_progress)?;
        self.list_plugins()?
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
        let mut doc = self.get_document(&request.id)?;
        if let Some(geometry) = &request.geometry {
            apply_geometry(&mut doc, geometry);
        }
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

    /// Exports frames of a stored document as a static responsive website into `request.dir`.
    pub fn export_website_to_dir(
        &self,
        request: &crate::dto::ExportWebsiteRequest,
        on_progress: &mut dyn FnMut(ExportProgress),
    ) -> Result<archa_export::html::WebsiteWriteOutcome> {
        let doc = self.get_document(&request.id)?;
        let origin = self.with_workspace(|w| w.find(&request.id).and_then(|s| s.origin.clone()));
        let ids: Vec<archa_core::Id> = if let Some(explicit) = &request.node_ids {
            explicit.clone()
        } else {
            doc.frames()
                .into_iter()
                .filter(|f| f.base().visible)
                .map(|f| f.id().clone())
                .collect()
        };
        let site_name = request
            .site_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&doc.meta.name);
        let picked_dir = Path::new(&request.dir);
        let site_dir = archa_export::html::resolve_website_output_dir(picked_dir, site_name);
        let site = archa_export::html::export_website(&doc, &ids, site_name, |src| {
            src.strip_prefix("asset:")
                .map(|rest| format!("assets/{rest}"))
        })?;
        let resolver = |src: &str| -> std::result::Result<Vec<u8>, String> {
            let Some(ref path) = origin else {
                return Err(format!(
                    "document {} has no .archa file to resolve {src}",
                    request.id
                ));
            };
            archa_storage::legacy::electron::read_asset(path, src).map_err(|e| e.to_string())
        };
        let job = self.start_job(&request.job_id)?;
        let write_opts = archa_export::html::WebsiteWriteOptions {
            optimize_images: request.optimize_images,
            zip: request.zip,
        };
        let result = archa_export::html::write_website_to_dir(
            &site,
            &site_dir,
            &write_opts,
            origin
                .as_ref()
                .map(|_| &resolver as archa_export::AssetResolver<'_>),
            &job,
            on_progress,
        );
        self.end_job(&request.job_id);
        Ok(result?)
    }

    /// Captures an `http(s)` URL via the in-app browser's CDP measurement script, downloads safe
    /// remote `http(s)` images into `data:` URLs (manual redirect validation, private/loopback
    /// blocked, size-capped, timeout-bounded), and inserts measured canvas layers using the typed
    /// `archa_tools::capture` API. Shared by both the UI command and MCP `import_capture`.
    pub fn import_capture_url(
        &self,
        request: &crate::dto::ImportCaptureRequest,
    ) -> Result<crate::dto::ImportCaptureOutcome> {
        const MAX_REMOTE_IMAGES: usize = 64;
        const MAX_TOTAL_FETCH_SECS: u64 = 30;

        let doc_ref = request.doc_id.as_ref().map(archa_core::Id::as_str);
        let doc_id = self.resolve_document(doc_ref)?;
        let viewport = request.viewport.as_deref().unwrap_or("desktop").to_owned();
        let section = request.section.and_then(|n| usize::try_from(n).ok());
        let cache = Mutex::new(HashMap::<String, Option<String>>::new());
        let fetched_count = Mutex::new(0_usize);
        let deadline = std::time::Instant::now() + Duration::from_secs(MAX_TOTAL_FETCH_SECS);
        let image_for = |raw_src: &str| -> Option<String> {
            let trimmed = raw_src.trim();
            if let Some(hit) = cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(trimmed)
                .cloned()
            {
                return hit;
            }
            if !trimmed.starts_with("data:image/") {
                if std::time::Instant::now() >= deadline {
                    return None;
                }
                let mut count = fetched_count.lock().unwrap_or_else(PoisonError::into_inner);
                if *count >= MAX_REMOTE_IMAGES {
                    return None;
                }
                *count += 1;
            }
            let fetched = crate::safe_fetch::fetch_safe_image_data_url(trimmed);
            cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(trimmed.to_owned(), fetched.clone());
            fetched
        };
        let captured = Mutex::new(None::<archa_tools::capture::ImportCaptureResult>);
        self.with_document_tool(&doc_id, |ctx| {
            let result = archa_tools::capture::import_capture_via_browser(
                ctx,
                &request.url,
                &viewport,
                section,
                request.x,
                request.y,
                request.name.as_deref(),
                &image_for,
            )?;
            *captured.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
            Ok(Value::Null)
        })?;
        let res = captured
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
            .ok_or_else(|| ApiError::NotFound("import_capture returned no result".to_owned()))?;
        Ok(crate::dto::ImportCaptureOutcome {
            doc_id,
            root_id: res.root_id,
            url: res.url,
            frames: res.counts.frames,
            texts: res.counts.texts,
            images: res.counts.images,
            vectors: res.counts.vectors,
            dropped: res.dropped,
        })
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

    pub(crate) fn start_job(&self, id: &JobId) -> Result<ExportJob> {
        let mut jobs = self.jobs.lock().unwrap_or_else(PoisonError::into_inner);
        if jobs.contains_key(id) {
            return Err(ApiError::JobRunning(id.to_string()));
        }
        let cancel = CancelToken::new();
        jobs.insert(id.clone(), cancel.clone());
        Ok(ExportJob::new(id.clone(), cancel))
    }

    pub(crate) fn end_job(&self, id: &JobId) {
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
        tools.extend(crate::video::tools::list());
        tools.extend(crate::assets::tools::list());
        tools.extend(crate::ai_tools::list());
        tools.extend(crate::skills::list_tools());
        tools.extend(crate::glossary::list_tools());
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
        if crate::video::tools::is_video_tool(name) {
            return self.call_video_tool(name, &input);
        }
        if crate::assets::tools::is_asset_tool(name) {
            return self.call_asset_tool(name, &input);
        }
        if crate::ai_tools::is_ai_tool(name) {
            return self.call_ai_tool(name, &input);
        }
        if crate::skills::is_skills_tool(name) {
            return self.call_skills_tool(name, &input);
        }
        if crate::glossary::is_glossary_tool(name) {
            return self.call_glossary_tool(name, &input);
        }
        // Unify MCP `import_capture` with the UI path so both download remote images safely.
        if name == "import_capture" {
            let url =
                input
                    .get("url")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ToolError::BadInput {
                        tool: "import_capture",
                        reason: "missing string argument `url`".to_owned(),
                    })?;
            let req = crate::dto::ImportCaptureRequest {
                doc_id: doc.and_then(|d| archa_core::Id::parse(d).ok()),
                url: url.to_owned(),
                section: input
                    .get("section")
                    .and_then(Value::as_u64)
                    .and_then(|n| u32::try_from(n).ok()),
                viewport: input
                    .get("viewport")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned),
                name: input
                    .get("name")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned),
                x: input.get("x").and_then(Value::as_f64),
                y: input.get("y").and_then(Value::as_f64),
            };
            let out = self.import_capture_url(&req)?;
            return Ok(serde_json::json!({
                "ok": true,
                "url": out.url,
                "rootId": out.root_id,
                "counts": {
                    "frames": out.frames,
                    "texts": out.texts,
                    "images": out.images,
                    "vectors": out.vectors
                },
                "dropped": out.dropped
            }));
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
        self.with_document_tool(&id, |ctx| Ok(self.tools.call(name, input.clone(), ctx)?))
    }

    // ---- Model APIs (providers, OS keyring vault, catalog cache)
    #[must_use]
    pub fn providers_overview(&self) -> ProvidersOverview {
        self.providers.overview()
    }

    pub fn providers_set_key(
        &self,
        provider: &str,
        key: Option<&str>,
    ) -> Result<ProvidersOverview> {
        Ok(self.providers.set_key(provider, key)?)
    }

    pub fn providers_select(
        &self,
        capability: Capability,
        provider: Option<&str>,
        model: Option<&str>,
    ) -> Result<ProvidersOverview> {
        Ok(self.providers.select(capability, provider, model)?)
    }

    pub fn providers_models(
        &self,
        provider: &str,
        capability: Capability,
        refresh: bool,
    ) -> Result<ProviderModelsResult> {
        Ok(self.providers.models(provider, capability, refresh)?)
    }

    #[must_use]
    pub fn providers_test(
        &self,
        provider: &str,
        key_override: Option<&str>,
        capability: Option<Capability>,
        model: Option<&str>,
    ) -> ProviderTestResult {
        self.providers
            .test(provider, key_override, capability, model)
    }

    pub fn ai_complete(&self, req: &ChatRequest) -> Result<LlmResponse> {
        Ok(self.providers.complete(req)?)
    }

    pub fn ai_generate_image(&self, req: &ImageRequest) -> Result<ImageResponse> {
        Ok(self.providers.generate_image(req)?)
    }

    pub fn ai_decide(&self, req: &DecisionRequest) -> Result<DecisionResponse> {
        Ok(self.providers.decide(req)?)
    }

    // ---- agent adapters, chat store, memory & orchestrate hub
    #[must_use]
    pub fn list_agent_adapters(&self) -> Vec<AdapterInfo> {
        list_adapters()
    }

    /// Like `list_agent_adapters` but also runs `--version` on each found CLI (slow, cached).
    #[must_use]
    pub fn probe_agent_adapters(&self) -> Vec<AdapterInfo> {
        probe_adapters()
    }

    /// Models, effort levels and minimum CLI versions of one agent CLI. Cached; `refresh` asks the
    /// CLI again. Can take seconds the first time: call off the UI path.
    pub fn agent_model_catalog(&self, agent_id: &str, refresh: bool) -> Result<ModelCatalog> {
        let id = AdapterId::parse(agent_id).ok_or_else(|| {
            archa_ai::AiError::Unsupported(format!("Unknown agent \"{agent_id}\""))
        })?;
        Ok(model_catalog(id, refresh))
    }

    #[must_use]
    pub fn chat_list(&self, doc_id: &str) -> Vec<ChatMessage> {
        self.chat_store.list(doc_id)
    }

    pub fn chat_append(&self, doc_id: &str, msg: ChatMessage) -> Result<()> {
        Ok(self.chat_store.append(doc_id, msg)?)
    }

    pub fn chat_delete_thread(&self, doc_id: &str, thread_id: &str) {
        self.chat_store.delete_thread(doc_id, thread_id);
    }

    #[must_use]
    pub fn memory_list(&self, scope: Option<&str>) -> Vec<MemoryEntry> {
        self.memory_store.list(scope)
    }

    pub fn memory_remember(
        &self,
        key: &str,
        text: &str,
        scope: Option<&str>,
    ) -> Result<MemoryEntry> {
        Ok(self.memory_store.remember(key, text, scope)?)
    }

    pub fn memory_forget(&self, key_or_id: &str) -> Result<bool> {
        Ok(self.memory_store.forget(key_or_id)?)
    }

    #[must_use]
    pub fn memory_recall(&self, query: Option<&str>, scope: Option<&str>) -> Vec<MemoryEntry> {
        self.memory_store.recall(query, scope)
    }

    fn build_mcp_config(
        data_dir: Option<&Path>,
        adapter: AdapterId,
        doc_id: Option<&str>,
        thread_id: Option<&str>,
        run_id: Option<&str>,
        allowed_tools: Vec<String>,
    ) -> Result<McpRunConfig> {
        let Some(command) = find_mcp_bin() else {
            tracing::warn!(
                adapter = adapter.bin(),
                "archa-mcp binary not found; refusing to launch agent CLI without archadev MCP tools"
            );
            return Err(ApiError::Ai(archa_ai::AiError::Agent(
                "archa-mcp binary was not found alongside the app or on PATH; cannot expose archadev MCP tools to the agent CLI"
                    .to_owned(),
            )));
        };
        let mut args = Vec::new();
        let mut env = vec![("ARCHA_AGENT".to_owned(), adapter.bin().to_owned())];
        if let Some(dir) = data_dir {
            let dir_str = dir.to_string_lossy().into_owned();
            args.push("--data-dir".to_owned());
            args.push(dir_str.clone());
            env.push(("ARCHA_DATA_DIR".to_owned(), dir_str));
        }
        if let Some(doc) = doc_id.map(str::trim).filter(|s| !s.is_empty()) {
            args.push("--doc".to_owned());
            args.push(doc.to_owned());
            env.push(("ARCHA_DOC_ID".to_owned(), doc.to_owned()));
        }
        if adapter != AdapterId::Agy {
            args.push("--agent".to_owned());
            args.push(adapter.bin().to_owned());
        }
        if let Some(tid) = thread_id.map(str::trim).filter(|s| !s.is_empty()) {
            args.push("--thread".to_owned());
            args.push(tid.to_owned());
            env.push(("ARCHA_THREAD_ID".to_owned(), tid.to_owned()));
        }
        if let Some(run) = run_id.map(str::trim).filter(|s| !s.is_empty()) {
            // Lets the desktop attribute this server's document changes to this run's cursor.
            env.push(("ARCHA_RUN_ID".to_owned(), run.to_owned()));
        }
        Ok(McpRunConfig {
            command,
            args,
            env,
            config_file: None,
            allowed_tools,
        })
    }

    /// Spawns a real agent CLI subprocess (`claude`, `agy`, or `codex`) from a restricted
    /// [`AgentCliRequest`] (binary, env, MCP config, and cwd are resolved & validated strictly on
    /// the Rust side) and streams parsed events live via `on_event`.
    pub fn run_agent_cli<F>(&self, req: &AgentCliRequest, on_event: F) -> Result<CliRunOutcome>
    where
        F: FnMut(&AgentEvent),
    {
        // Model, effort and fast mode are checked against the CLI's own catalog before they can
        // reach an argument list (Antigravity folds the effort into the model id here).
        let mut checked = req.clone();
        if req.model.is_some() || req.effort.is_some() {
            let catalog = model_catalog_for_run(req.adapter);
            let sel = resolve_selection(
                &catalog,
                req.model.as_deref(),
                req.effort.as_deref(),
                req.fast_mode,
            )?;
            checked.model = sel.model;
            checked.effort = sel.effort;
            checked.fast_mode = sel.fast_mode;
        } else {
            checked.fast_mode = false;
        }
        let req = &checked;
        let mut cfg = resolve_cli_request(req, self.data_dir.as_deref(), self.data_dir.as_deref())?;
        let account_agent = match req.adapter {
            AdapterId::Claude => archa_ai::agent::AccountAgent::Claude,
            AdapterId::Agy => archa_ai::agent::AccountAgent::Agy,
            AdapterId::Codex => archa_ai::agent::AccountAgent::Codex,
        };
        let (account_env, _) = self
            .accounts
            .run_env(account_agent, req.account_id.as_deref())
            .map_err(|e| ApiError::Ai(archa_ai::AiError::Agent(e)))?;
        cfg.env.extend(account_env);
        let allowed_tools = self
            .list_tools()
            .into_iter()
            .map(|t| t.name.to_owned())
            .collect();
        cfg.mcp = Some(Self::build_mcp_config(
            self.data_dir.as_deref(),
            req.adapter,
            req.doc_id.as_deref(),
            None,
            req.run_id.as_deref(),
            allowed_tools,
        )?);
        let run = req.run_id.as_deref().map(|id| self.agent_runs.register(id));
        let outcome = match &run {
            Some(guard) => spawn_and_stream_cancellable(&cfg, guard.token(), on_event)?,
            None => spawn_and_stream(&cfg, on_event)?,
        };
        Ok(outcome)
    }

    /// Stops the agent run with this id (its whole process tree). `false` if it is not running.
    #[must_use]
    pub fn stop_agent_run(&self, run_id: &str) -> bool {
        self.agent_runs.stop(run_id)
    }

    pub fn orchestra_delegate(&self, req: DelegateRequest) -> Result<OrchestraWorker> {
        if let Some(runner) = self.worker_runner.clone() {
            return Ok(self
                .orchestra
                .delegate_and_spawn(req, move |wid, task| runner(wid, task))?);
        }
        let agent_cfg = self
            .list_agent_adapters()
            .into_iter()
            .find(|a| a.available)
            .map(|a| a.id);
        let data_dir = self.data_dir.clone();
        let allowed_tools: Vec<String> = self
            .list_tools()
            .into_iter()
            .map(|t| t.name.to_owned())
            .collect();
        Ok(self.orchestra.delegate_and_spawn(req, move |wid, task| {
            if let Some(adapter) = agent_cfg {
                let mut env = vec![
                    ("ARCHA_AGENT".to_owned(), adapter.bin().to_owned()),
                    ("ARCHA_THREAD_ID".to_owned(), wid.to_owned()),
                    ("NO_COLOR".to_owned(), "1".to_owned()),
                    ("MCP_TOOL_TIMEOUT".to_owned(), "660000".to_owned()),
                ];
                if let Some(dir) = &data_dir {
                    env.push((
                        "ARCHA_DATA_DIR".to_owned(),
                        dir.to_string_lossy().into_owned(),
                    ));
                }
                let mcp = Self::build_mcp_config(
                    data_dir.as_deref(),
                    adapter,
                    None,
                    Some(wid),
                    None,
                    allowed_tools.clone(),
                )
                .map_err(|e| e.to_string())?;
                let cfg = CliRunConfig {
                    adapter,
                    bin: None,
                    prompt: task.to_owned(),
                    model: None,
                    session_id: None,
                    effort: None,
                    cwd: None,
                    env,
                    extra_args: Vec::new(),
                    timeout_ms: Some(240_000),
                    mcp: Some(mcp),
                    include_designer_prompt: true,
                    research: false,
                    fast_mode: false,
                    images: Vec::new(),
                };
                match spawn_and_stream(&cfg, |_| {}) {
                    Ok(out) if !out.failed => return Ok(out.final_text),
                    Ok(out) => {
                        let detail = if out.stderr.trim().is_empty() {
                            out.final_text
                        } else {
                            out.stderr
                        };
                        return Err(format!("worker CLI failed: {detail}"));
                    }
                    Err(e) => return Err(e.to_string()),
                }
            }
            let store = ProviderStore::open(data_dir.as_deref());
            match store.complete(&ChatRequest::new("", vec![Message::user(task.to_owned())])) {
                Ok(resp) => Ok(resp.text),
                Err(e) => Err(format!(
                    "No agent CLI (claude/agy/codex) or configured LLM provider available: {e}"
                )),
            }
        })?)
    }

    pub fn orchestra_tell(&self, worker: &str, message: &str) -> Result<TellWorkerResult> {
        Ok(self.orchestra.tell(worker, message)?)
    }

    #[must_use]
    pub fn orchestra_wait(&self, workers: Option<&[String]>) -> Vec<OrchestraWorker> {
        self.orchestra.wait_snapshot(workers)
    }

    /// Blocks until matching workers complete or `timeout` elapses (default 240s, matching Electron).
    #[must_use]
    pub fn orchestra_wait_blocking(
        &self,
        workers: Option<&[String]>,
        timeout: Option<Duration>,
    ) -> WaitWorkersResult {
        let dur = timeout.unwrap_or(DEFAULT_WAIT_TIMEOUT);
        self.orchestra.wait_blocking(workers, dur)
    }

    #[must_use]
    pub fn orchestra_list(&self, parent_thread_id: Option<&str>) -> Vec<OrchestraWorker> {
        self.orchestra.list_workers(parent_thread_id)
    }

    // ---- agent
    /// Runs a single direct-API agent turn using the configured LLM provider.
    pub fn run_agent(&self, request: &AgentRunRequest) -> Result<String> {
        let model = request.model.clone().unwrap_or_default();
        let req = ChatRequest::new(model, vec![Message::user(request.prompt.clone())]);
        let resp = self.providers.complete(&req)?;
        Ok(resp.text)
    }
}

/// Puts the renderer's boxes on `doc` (unknown ids are ignored: the document may have moved on).
fn apply_geometry(doc: &mut Document, geometry: &[crate::dto::NodeGeometry]) {
    for g in geometry {
        if let Some(node) = doc.node_mut(&g.id) {
            let base = node.base_mut();
            base.x = g.x;
            base.y = g.y;
            base.width = g.width;
            base.height = g.height;
        }
    }
}
