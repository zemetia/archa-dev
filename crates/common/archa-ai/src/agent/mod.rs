//! The agent: plan, reasoning metadata, CLI stream parsers, chat/memory stores, and orchestra delegation.

mod accounts;
mod adapter_probe;
mod adapters;
mod agent_loop;
mod bin_resolve;
mod chat_store;
mod events;
mod images;
mod mcp_call;
mod memory;
mod models;
mod orchestra;
mod plan;
mod prompt_file;
mod prompts;
mod redact;
mod runner;
mod watchdog;
mod win_spawn;

pub use accounts::{
    AccountAgent, AccountManager, AccountsOverview, AgentAccount, AgentCli, CreateAccountRequest,
    HostLogin, Identity, KeyringBackend, LoginState, OsKeyring, StoreFile, StoredAccount,
    UpdateAccountRequest, agy_identity, claude_identity, codex_identity, extract_login_url,
    friendly_login_error, needs_code_prompt, profiles_dir, strip_ansi, validate_email,
};
pub use adapter_probe::{FAIL_TTL, ProbeKey, cached_outcome, probe_cached_with};
pub use adapters::{
    AdapterId, AdapterInfo, AgyParser, ClaudeParser, CodexParser, StreamParser, list_adapters,
    parser_for, probe_adapters,
};
pub use agent_loop::{AgentLoop, StepOutcome};
pub use bin_resolve::{ResolveEnv, clean_version_output, find_bin, probe_version, resolve_bin_in};
pub use chat_store::{ChatMessage, ChatRole, ChatStore, ChatThreadFile};
pub use events::{
    AgentEvent, Phase, StepMeta, TaskProfile, TaskSize, ToolImage, classify_task,
    extract_step_meta, normalize_plan_steps, tool_summary,
};
pub use images::{
    ChatImageInput, MAX_CHAT_IMAGE_BYTES, MAX_CHAT_IMAGES, MAX_CHAT_IMAGES_TOTAL_BYTES,
    TempImageFiles, ValidatedChatImage, claude_multimodal_stdin, cleanup_orphan_image_files,
    format_image_paths_note, image_temp_dir, validate_chat_images, write_temp_images,
};
pub use memory::{MemoryEntry, MemoryStore};
pub use models::{
    AgentModel, CatalogSource, ModelCatalog, ModelGroup, ResolvedSelection, model_catalog,
    model_catalog_for_run, resolve_selection,
};
pub use orchestra::{
    DEFAULT_WAIT_TIMEOUT, DelegateRequest, MAX_WORKERS, OrchestraHub, OrchestraWorker,
    TellWorkerResult, WaitWorkersResult, WorkerStatus,
};
pub use plan::{Plan, PlanStep};
pub use prompts::{
    CORE_GUIDES, DESIGNER_PROMPT, EXECUTE_API_DOC, GUIDE_INDEX, agy_tools_note,
    claude_design_system, format_agy_tool_list,
};
pub use runner::{
    AgentCliRequest, BuiltCliCommand, CliRunConfig, CliRunOutcome, McpRunConfig, TempMcpConfig,
    build_cli_command, cleanup_orphan_mcp_configs, find_mcp_bin, mcp_temp_dir, prepare_agy_mcp,
    resolve_cli_request, spawn_and_stream, spawn_and_stream_cancellable, spawn_built_and_stream,
    spawn_built_and_stream_cancellable, validate_bin_for_adapter, validate_cwd, validate_env_key,
    validate_mcp_env_key, write_mcp_config_file,
};
pub use watchdog::{CancelToken, DEFAULT_IDLE, DEFAULT_TOTAL, Expiry, Watchdog};
