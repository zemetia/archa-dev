//! Streaming event types & task reasoning metadata matching Electron's `agent-adapters.ts` and `reasoning.ts`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Phases of the reasoning workflow (Electron `PHASES`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Understand,
    Plan,
    Build,
    Check,
    Report,
}

impl Phase {
    #[must_use]
    pub fn parse(raw: Option<&str>) -> Option<Self> {
        let s = raw?.trim().to_ascii_lowercase();
        match s.as_str() {
            "understand" => Some(Self::Understand),
            "plan" => Some(Self::Plan),
            "build" => Some(Self::Build),
            "check" => Some(Self::Check),
            "report" => Some(Self::Report),
            _ => None,
        }
    }
}

/// Task complexity classification (Electron `TASK_PROFILES`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskSize {
    Quick,
    Standard,
    Complex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskProfile {
    pub size: TaskSize,
    pub label: &'static str,
    pub effort: &'static str,
    pub max_revisions: u32,
}

impl TaskSize {
    #[must_use]
    pub const fn profile(self) -> TaskProfile {
        match self {
            Self::Quick => TaskProfile {
                size: Self::Quick,
                label: "Quick edit",
                effort: "low",
                max_revisions: 1,
            },
            Self::Standard => TaskProfile {
                size: Self::Standard,
                label: "Design task",
                effort: "medium",
                max_revisions: 2,
            },
            Self::Complex => TaskProfile {
                size: Self::Complex,
                label: "Complex design",
                effort: "high",
                max_revisions: 3,
            },
        }
    }
}

/// Lightweight heuristic matching Electron's `classifyTask`.
#[must_use]
pub fn classify_task(prompt: &str) -> TaskProfile {
    let lower = prompt.to_ascii_lowercase();
    let words = lower.split_whitespace().count();
    let complex_markers = [
        "landing page",
        "dashboard",
        "multi-screen",
        "onboarding flow",
        "design system",
        "pricing page",
        "in parallel",
        "research",
    ];
    let quick_markers = [
        "rename",
        "change color",
        "change colour",
        "move ",
        "resize",
        "delete",
        "hide ",
        "show ",
        "fix typo",
    ];
    if complex_markers.iter().any(|m| lower.contains(m)) || words >= 30 {
        TaskSize::Complex.profile()
    } else if words <= 10 && quick_markers.iter().any(|m| lower.contains(m)) {
        TaskSize::Quick.profile()
    } else {
        TaskSize::Standard.profile()
    }
}

/// Reasoning metadata attached to each tool step (Electron `STEP_FIELDS` / `StepMeta`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<Phase>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Vec<String>>,
}

/// Normalizes `set_plan` step list: up to 8 items, max 120 chars each (Electron `planSteps`).
#[must_use]
pub fn normalize_plan_steps(value: &Value) -> Vec<String> {
    let parsed: Option<Value> = match value {
        Value::String(s) => serde_json::from_str(s).ok(),
        other => Some(other.clone()),
    };
    let Some(Value::Array(items)) = parsed else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| match item {
            Value::String(s) => Some(s.as_str()),
            Value::Object(map) => ["title", "label", "text", "step", "content", "name"]
                .iter()
                .find_map(|k| map.get(*k).and_then(Value::as_str)),
            _ => None,
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(8)
        .map(|s| s.chars().take(120).collect())
        .collect()
}

/// Image payload returned by a tool (e.g. screenshot).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolImage {
    pub mime: String,
    pub data: String,
}

/// Stream event produced by CLI adapters and direct API agent runs (matches Electron `AgentEvent`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum AgentEvent {
    Session {
        id: String,
    },
    Delta {
        text: String,
    },
    Thinking {
        text: String,
    },
    Thought {
        text: String,
        ms: u64,
    },
    Text {
        text: String,
    },
    Tool {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none", rename = "callId")]
        call_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        meta: Option<StepMeta>,
    },
    Result {
        #[serde(rename = "callId")]
        call_id: String,
        text: String,
        failed: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        images: Vec<ToolImage>,
    },
    Error {
        text: String,
    },
    Final {
        text: String,
    },
    Turn {
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none", rename = "costUsd")]
        cost_usd: Option<f64>,
    },
}

/// One-line chat summary for a tool call (`mcp__archadev__` prefix allowed), matching Electron `toolSummary`.
#[must_use]
pub fn tool_summary(name: &str, input: &Value) -> String {
    let short = name.strip_prefix("mcp__archadev__").unwrap_or(name);
    if let Some(line) = super::mcp_call::canvas_summary(short, input) {
        return line;
    }
    let s = |k: &str| input.get(k).and_then(Value::as_str).unwrap_or("");
    match short {
        "get_state" => "get_state · read the canvas".to_owned(),
        "set_plan" => {
            let steps = input
                .get("steps")
                .map(normalize_plan_steps)
                .unwrap_or_default();
            format!("plan · {} steps", steps.len())
        }
        "browser" => {
            let action = s("action");
            let extra = if !s("query").is_empty() {
                format!(" \"{}\"", s("query"))
            } else if !s("url").is_empty() {
                let u: String = s("url").chars().take(120).collect();
                format!(" {u}")
            } else if !s("ref").is_empty() {
                format!(" {}", s("ref"))
            } else {
                String::new()
            };
            format!("browser · {action}{extra}")
        }
        "execute" => {
            if let Some(code) = input.get("code").and_then(Value::as_str) {
                let lines = code.lines().count();
                let unit = if lines == 1 { "line" } else { "lines" };
                format!("execute · {lines} {unit}")
            } else if let Some(edit_id) = input.get("editId").and_then(Value::as_str) {
                format!("execute · patch {edit_id}")
            } else {
                "execute".to_owned()
            }
        }
        "tell_worker" => {
            let msg: String = s("message").chars().take(80).collect();
            format!("tell {} · {msg}", s("worker"))
        }
        "wait_workers" => "waiting for the team".to_owned(),
        other => other.to_owned(),
    }
}

/// Extracts `StepMeta` (`why`, `phase`, `step`, `plan`) from a tool call input object.
#[must_use]
pub fn extract_step_meta(tool_name: &str, input: &Value) -> Option<StepMeta> {
    let why = input
        .get("why")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let phase = Phase::parse(input.get("phase").and_then(Value::as_str));
    let step = input.get("step").and_then(|v| match v {
        Value::Number(n) => n.as_u64().and_then(|x| u32::try_from(x).ok()),
        Value::String(s) => s.trim().parse::<u32>().ok(),
        _ => None,
    });
    let short = tool_name
        .strip_prefix("mcp__archadev__")
        .unwrap_or(tool_name);
    let plan = if short == "set_plan" {
        input
            .get("steps")
            .map(normalize_plan_steps)
            .filter(|v| !v.is_empty())
    } else {
        None
    };
    if why.is_none() && phase.is_none() && step.is_none() && plan.is_none() {
        None
    } else {
        Some(StepMeta {
            why,
            phase,
            step,
            plan,
        })
    }
}
