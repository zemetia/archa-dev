//! The agent: plan, reasoning metadata, CLI stream parsers, chat/memory stores, and orchestra delegation.

mod adapters;
mod agent_loop;
mod chat_store;
mod events;
mod memory;
mod orchestra;
mod plan;

pub use adapters::{
    AdapterId, AdapterInfo, AgyParser, ClaudeParser, CodexParser, ModelOption, StreamParser,
    default_models, find_bin, list_adapters, parser_for,
};
pub use agent_loop::{AgentLoop, StepOutcome};
pub use chat_store::{ChatMessage, ChatRole, ChatStore, ChatThreadFile};
pub use events::{
    AgentEvent, Phase, StepMeta, TaskProfile, TaskSize, ToolImage, classify_task,
    extract_step_meta, normalize_plan_steps, tool_summary,
};
pub use memory::{MemoryEntry, MemoryStore};
pub use orchestra::{
    DelegateRequest, MAX_WORKERS, OrchestraHub, OrchestraWorker, TellWorkerResult, WorkerStatus,
};
pub use plan::{Plan, PlanStep};
