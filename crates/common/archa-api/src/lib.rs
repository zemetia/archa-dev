//! Application API. Everything the UI, CLI and MCP can do is a method on [`Api`].
//! Keep methods small and domain-free: validate, call a domain crate, map the error.

mod agent_runs;
mod ai_tools;
mod api;
mod documents;
mod error;
mod export_tools;
mod imaging_tools;
pub mod safe_fetch;

pub mod dto;
pub mod glossary;
pub mod ipc;
pub mod plugins;
pub mod skills;

pub use api::{Api, WorkerRunner};
pub use archa_glossary::{
    GlossaryCategoryCount, GlossaryDomain, GlossaryEntry, GlossaryListResult, GlossarySummary,
};
pub use error::{ApiError, Result};
pub use imaging_tools::{
    ChromaKeyRequest, ChromaKeyResponse, ProcessImageRequest, ProcessImageResponse,
};
pub use plugins::{
    DEFAULT_PLUGIN_BASE_URL, PLUGIN_ID_BG_REMOVE, PluginCapabilities, PluginDownloadProgress,
    PluginFile, PluginFileKind, PluginManifest, PluginState, PluginStatus, RemoveBackgroundRequest,
    RemoveBackgroundResult,
};
pub use skills::{
    AgentReadSkillResult, SkillContent, SkillInfo, SkillSourceSummary, SkillsOverview,
};

// Callers (apps/desktop, apps/cli, archa-mcp) depend on this crate only; they get these re-exported.
pub use archa_ai::agent::{
    AdapterId, AdapterInfo, AgentCliRequest, AgentEvent, AgentModel, BuiltCliCommand,
    CatalogSource, ChatImageInput, ChatMessage, ChatRole, CliRunConfig, CliRunOutcome,
    DEFAULT_WAIT_TIMEOUT, DelegateRequest, McpRunConfig, MemoryEntry, ModelCatalog, ModelGroup,
    OrchestraWorker, Phase, StepMeta, TaskSize, TellWorkerResult, WaitWorkersResult, WorkerStatus,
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
