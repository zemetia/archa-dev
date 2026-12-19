//! The agent: a plan plus a loop that alternates model calls and tool calls.

#[path = "loop.rs"]
mod agent_loop;
mod plan;

pub use agent_loop::{AgentLoop, StepOutcome};
pub use plan::{Plan, PlanStep};
