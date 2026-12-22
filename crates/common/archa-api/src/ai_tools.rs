//! Electron 1.20.0 AI, memory, planning, and orchestration MCP tools hosted in `archa-api`.
//! All tool names match Electron's `packages/protocol/src/tools.ts` verbatim.

use archa_ai::ImageRequest;
use archa_ai::agent::{DelegateRequest, normalize_plan_steps};
use archa_tools::{ToolError, ToolInfo, ToolScope};
use serde_json::{Value, json};

use crate::{Api, Result};

fn info(
    name: &'static str,
    description: &'static str,
    input_schema: Value,
    scope: ToolScope,
) -> ToolInfo {
    ToolInfo {
        name,
        description,
        input_schema,
        scope,
    }
}

#[allow(clippy::too_many_lines)]
pub(crate) fn list() -> Vec<ToolInfo> {
    vec![
        info(
            "say",
            "Post a short status message to the chat timeline while working.",
            json!({
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "Short message for the user" }
                },
                "required": ["text"]
            }),
            ToolScope::Global,
        ),
        info(
            "set_plan",
            "Set the ordered checklist of steps (up to 8) for the current task.",
            json!({
                "type": "object",
                "properties": {
                    "steps": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Ordered step titles (max 8)"
                    }
                },
                "required": ["steps"]
            }),
            ToolScope::Global,
        ),
        info(
            "done",
            "Mark the current task as finished with a concise summary.",
            json!({
                "type": "object",
                "properties": {
                    "summary": { "type": "string", "description": "Short completion summary" }
                }
            }),
            ToolScope::Global,
        ),
        info(
            "remember",
            "Save a note to persistent agent memory.",
            json!({
                "type": "object",
                "properties": {
                    "key": { "type": "string", "description": "Short memory key" },
                    "text": { "type": "string", "description": "Content to remember" },
                    "scope": { "type": "string", "description": "Optional scope (document or global)" }
                },
                "required": ["key", "text"]
            }),
            ToolScope::Global,
        ),
        info(
            "forget",
            "Delete a memory entry by key or id.",
            json!({
                "type": "object",
                "properties": {
                    "key": { "type": "string", "description": "Memory key or entry id" }
                },
                "required": ["key"]
            }),
            ToolScope::Global,
        ),
        info(
            "recall",
            "Search persistent agent memory.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Optional search term" },
                    "scope": { "type": "string", "description": "Optional scope filter" }
                }
            }),
            ToolScope::Global,
        ),
        info(
            "delegate",
            "Orchestrate mode only: delegate a subtask to a named worker thread.",
            json!({
                "type": "object",
                "properties": {
                    "parentThreadId": { "type": "string", "description": "Lead thread id" },
                    "name": { "type": "string", "description": "Worker name" },
                    "task": { "type": "string", "description": "Worker brief/task" }
                },
                "required": ["name", "task"]
            }),
            ToolScope::Global,
        ),
        info(
            "wait_workers",
            "Orchestrate mode only: read status and reports of delegated workers.",
            json!({
                "type": "object",
                "properties": {
                    "workers": { "type": "array", "items": { "type": "string" } },
                    "timeoutSec": { "type": "number", "minimum": 5, "maximum": 600 }
                }
            }),
            ToolScope::Global,
        ),
        info(
            "tell_worker",
            "Orchestrate mode only: send a follow-up message to a delegated worker.",
            json!({
                "type": "object",
                "properties": {
                    "worker": { "type": "string", "description": "Worker name or thread id" },
                    "message": { "type": "string", "description": "Follow-up instruction" }
                },
                "required": ["worker", "message"]
            }),
            ToolScope::Global,
        ),
        info(
            "generate_image",
            "Generate a new AI image using the image model configured in Settings → Model APIs.",
            json!({
                "type": "object",
                "properties": {
                    "prompt": { "type": "string" },
                    "model": { "type": "string" },
                    "aspectRatio": { "type": "string" }
                },
                "required": ["prompt"]
            }),
            ToolScope::Global,
        ),
    ]
}

pub(crate) fn is_ai_tool(name: &str) -> bool {
    matches!(
        name,
        "say"
            | "set_plan"
            | "done"
            | "remember"
            | "forget"
            | "recall"
            | "delegate"
            | "wait_workers"
            | "tell_worker"
            | "generate_image"
    )
}

fn str_arg<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

impl Api {
    #[allow(clippy::too_many_lines)]
    pub(crate) fn call_ai_tool(&self, name: &str, input: &Value) -> Result<Value> {
        match name {
            "say" => {
                let text = str_arg(input, "text").ok_or_else(|| ToolError::BadInput {
                    tool: "say",
                    reason: "missing `text`".to_owned(),
                })?;
                Ok(json!({ "ok": true, "text": text }))
            }
            "set_plan" => {
                let steps = input
                    .get("steps")
                    .map(normalize_plan_steps)
                    .unwrap_or_default();
                Ok(json!({ "ok": true, "steps": steps }))
            }
            "done" => {
                let summary = str_arg(input, "summary").unwrap_or("Done.");
                Ok(json!({ "ok": true, "summary": summary }))
            }
            "remember" => {
                let key = str_arg(input, "key").ok_or_else(|| ToolError::BadInput {
                    tool: "remember",
                    reason: "missing `key`".to_owned(),
                })?;
                let text = str_arg(input, "text").ok_or_else(|| ToolError::BadInput {
                    tool: "remember",
                    reason: "missing `text`".to_owned(),
                })?;
                let entry = self.memory_remember(key, text, str_arg(input, "scope"))?;
                Ok(serde_json::to_value(entry)?)
            }
            "forget" => {
                let key = str_arg(input, "key").ok_or_else(|| ToolError::BadInput {
                    tool: "forget",
                    reason: "missing `key`".to_owned(),
                })?;
                let removed = self.memory_forget(key)?;
                Ok(json!({ "ok": true, "removed": removed }))
            }
            "recall" => {
                let entries = self.memory_recall(str_arg(input, "query"), str_arg(input, "scope"));
                Ok(serde_json::to_value(entries)?)
            }
            "delegate" => {
                let name = str_arg(input, "name").ok_or_else(|| ToolError::BadInput {
                    tool: "delegate",
                    reason: "missing `name`".to_owned(),
                })?;
                let task = str_arg(input, "task").ok_or_else(|| ToolError::BadInput {
                    tool: "delegate",
                    reason: "missing `task`".to_owned(),
                })?;
                let parent_thread_id = str_arg(input, "parentThreadId")
                    .unwrap_or("default")
                    .to_owned();
                let worker = self.orchestra_delegate(DelegateRequest {
                    parent_thread_id,
                    name: name.to_owned(),
                    task: task.to_owned(),
                })?;
                Ok(serde_json::to_value(worker)?)
            }
            "wait_workers" => {
                let filter: Option<Vec<String>> =
                    input.get("workers").and_then(Value::as_array).map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    });
                let timeout_sec = input
                    .get("timeoutSec")
                    .and_then(Value::as_u64)
                    .map(|s| s.clamp(5, 600));
                let res = self.orchestra_wait_blocking(
                    filter.as_deref(),
                    timeout_sec.map(std::time::Duration::from_secs),
                );
                Ok(serde_json::to_value(res)?)
            }
            "tell_worker" => {
                let worker = str_arg(input, "worker").ok_or_else(|| ToolError::BadInput {
                    tool: "tell_worker",
                    reason: "missing `worker`".to_owned(),
                })?;
                let message = str_arg(input, "message").ok_or_else(|| ToolError::BadInput {
                    tool: "tell_worker",
                    reason: "missing `message`".to_owned(),
                })?;
                let res = self.orchestra_tell(worker, message)?;
                Ok(serde_json::to_value(res)?)
            }
            "generate_image" => {
                let prompt = str_arg(input, "prompt").ok_or_else(|| ToolError::BadInput {
                    tool: "generate_image",
                    reason: "missing `prompt`".to_owned(),
                })?;
                let req = ImageRequest {
                    model: str_arg(input, "model").unwrap_or("").to_owned(),
                    prompt: prompt.to_owned(),
                    aspect_ratio: str_arg(input, "aspectRatio").map(str::to_owned),
                    input_images: Vec::new(),
                };
                let res = self.ai_generate_image(&req)?;
                Ok(serde_json::to_value(res)?)
            }
            other => Err(ToolError::Unknown(other.to_owned()).into()),
        }
    }
}
