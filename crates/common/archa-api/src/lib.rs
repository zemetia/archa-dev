//! Application API. Everything the UI, CLI and MCP can do is a method on [`Api`].
//! Keep methods small and domain-free: validate, call a domain crate, map the error.

mod accounts;
mod agent_runs;
mod ai_tools;
mod api;
mod assets;
mod documents;
mod error;
mod export_tools;
mod imaging_tools;
pub mod safe_fetch;

pub mod dto;
mod export_files;
pub mod glossary;
pub mod ipc;
pub mod plugins;
pub mod skills;
mod video;
mod website_source;

pub use api::{Api, WorkerRunner};
pub use archa_export::html::slug as website_slug;
pub use archa_glossary::{
    GlossaryCategoryCount, GlossaryDomain, GlossaryEntry, GlossaryListResult, GlossarySummary,
};
pub use assets::{AssetQuery, AssetRelocation, AssetRuntime, AssetUse};
pub use error::{ApiError, Result};
pub use export_files::ExportFileInput;
pub use imaging_tools::{
    ChromaKeyRequest, ChromaKeyResponse, ProcessImageRequest, ProcessImageResponse,
};
pub use plugins::{
    DEFAULT_PLUGIN_BASE_URL, PLUGIN_ID_BG_REMOVE, PLUGIN_ID_FFMPEG, PluginCapabilities,
    PluginDownloadProgress, PluginFile, PluginFileKind, PluginManifest, PluginState, PluginStatus,
    RemoveBackgroundRequest, RemoveBackgroundResult,
};
pub use skills::{
    AgentReadSkillResult, SkillContent, SkillInfo, SkillSourceSummary, SkillsOverview,
};
pub use video::VideoRuntime;
pub use video::{BundleSummary, ClipFrames, VideoProbe, VideoSnapshot, revision_of};
pub use website_source::{SiteAsset, SiteFile, SiteFont, WebsiteSourceRequest};

// Callers (apps/desktop, apps/cli, archa-mcp) depend on this crate only; they get these re-exported.
pub use archa_ai::agent::{
    AccountAgent, AccountManager, AccountsOverview, AdapterId, AdapterInfo, AgentAccount, AgentCli,
    AgentCliRequest, AgentEvent, AgentModel, BuiltCliCommand, CatalogSource, ChatImageInput,
    ChatMessage, ChatRole, CliRunConfig, CliRunOutcome, CreateAccountRequest, DEFAULT_WAIT_TIMEOUT,
    DelegateRequest, HostLogin, LoginState, McpRunConfig, MemoryEntry, ModelCatalog, ModelGroup,
    OrchestraWorker, Phase, StepMeta, TaskSize, TellWorkerResult, UpdateAccountRequest,
    WaitWorkersResult, WorkerStatus,
};
pub use archa_ai::providers::store::{
    CapabilitySetting, CapabilitySettings, KeySource, ProviderModelsResult, ProviderStatus,
    ProviderTestResult, ProvidersOverview,
};
pub use archa_ai::providers::{Capability, ModelInfo, ModelPricing, ProviderMeta};
pub use archa_ai::{
    AiError, ChatRequest, DecisionOption, DecisionRequest, DecisionResponse, GeneratedImage,
    ImageRequest, ImageResponse, LlmResponse, Message, Role, Usage,
};
pub use archa_assets::{
    AssetEntry, AssetKind, Filter as AssetFilter, FolderNode, Origin as AssetOrigin,
    Sort as AssetSort,
};
pub use archa_core::{CancelToken, Id, JobId};
pub use archa_export::{
    ExportFormat, ExportOutcome, ExportPhase, ExportProgress, QualityPreset, WebsiteWriteOptions,
    WebsiteWriteOutcome,
};
pub use archa_models::{
    self as models, ApplyResult, Document, DocumentSource, DocumentSummary, ImportReport, Op,
    apply_ops,
};
pub use archa_tools::{BrowserControl, NoBrowser, Result as ToolResult, ToolError, ToolInfo};
pub use archa_video::encode::{ExportIntent, ExportRequest as VideoExportRequest, VideoFormat};
pub use archa_video::{VideoProject, VideoSummary};
