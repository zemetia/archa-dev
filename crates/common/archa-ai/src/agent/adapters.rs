//! CLI launch-mode adapters and JSON stream parsers (ported from Electron `agent-adapters.ts`).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::adapter_probe::{FAIL_TTL, ProbeKey, cached_outcome, probe_cached_with};
use super::bin_resolve::{ResolveEnv, probe_version, resolve_bin_in};
use super::events::{AgentEvent, ToolImage, extract_step_meta, tool_summary};
use super::mcp_call::unwrap_mcp_call;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AdapterId {
    Claude,
    Agy,
    Codex,
}

impl AdapterId {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Agy => "agy",
            Self::Codex => "codex",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Agy => "Antigravity",
            Self::Codex => "Codex",
        }
    }

    #[must_use]
    pub const fn bin(self) -> &'static str {
        self.as_str()
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "claude" => Some(Self::Claude),
            "agy" => Some(Self::Agy),
            "codex" => Some(Self::Codex),
            _ => None,
        }
    }

    pub const ALL: [Self; 3] = [Self::Claude, Self::Agy, Self::Codex];
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterInfo {
    pub id: AdapterId,
    pub label: String,
    pub available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bin: Option<String>,
    /// `--version` output of the located CLI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Set when the CLI was found but `--version` failed to run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn info_for(
    id: AdapterId,
    found: Option<PathBuf>,
    probe: Option<Result<String, String>>,
) -> AdapterInfo {
    let (version, error) = match probe {
        Some(Ok(v)) => (Some(v), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, None),
    };
    AdapterInfo {
        id,
        label: id.label().to_owned(),
        available: found.is_some(),
        bin: found.map(|p| p.to_string_lossy().into_owned()),
        version,
        error,
    }
}

/// Lists all supported agent CLIs without running any of them: location only, plus the version
/// or failure if an earlier [`probe_adapters`] already learned it. Never blocks.
#[must_use]
pub fn list_adapters() -> Vec<AdapterInfo> {
    let env = ResolveEnv::from_process();
    AdapterId::ALL
        .iter()
        .map(|&id| {
            let found = resolve_bin_in(id.bin(), &env);
            let known = found
                .as_deref()
                .and_then(|p| cached_outcome(&ProbeKey::for_path(p)));
            info_for(id, found, known)
        })
        .collect()
}

/// Like [`list_adapters`] but runs `--version` for every found CLI (in parallel, cached and
/// single-flight per executable). Can take several seconds: call off the UI path.
#[must_use]
pub fn probe_adapters() -> Vec<AdapterInfo> {
    let env = ResolveEnv::from_process();
    let handles: Vec<_> = AdapterId::ALL
        .iter()
        .map(|&id| {
            let env = env.clone();
            std::thread::spawn(move || {
                let found = resolve_bin_in(id.bin(), &env);
                let probe = found.as_deref().map(|p| {
                    probe_cached_with(&ProbeKey::for_path(p), FAIL_TTL, || {
                        probe_version(p, Duration::from_secs(8))
                    })
                });
                info_for(id, found, probe)
            })
        })
        .collect();
    handles.into_iter().filter_map(|h| h.join().ok()).collect()
}

/// Line-oriented NDJSON stream parser for agent CLIs.
pub trait StreamParser: Send {
    fn line(&mut self, line: &str) -> Vec<AgentEvent>;
}

/// Factory returning the parser for a given adapter.
#[must_use]
pub fn parser_for(id: AdapterId) -> Box<dyn StreamParser> {
    match id {
        AdapterId::Claude => Box::new(ClaudeParser::default()),
        AdapterId::Agy => Box::new(AgyParser::default()),
        AdapterId::Codex => Box::new(CodexParser),
    }
}

fn clip(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_owned()
    } else {
        let mut out: String = s.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

fn extract_result_images(content: &Value) -> Vec<ToolImage> {
    let mut out = Vec::new();
    let Some(arr) = content.as_array() else {
        return out;
    };
    for block in arr {
        if block.get("type").and_then(Value::as_str) == Some("image")
            && let Some(src) = block.get("source")
            && let (Some(mime), Some(data)) = (
                src.get("media_type").and_then(Value::as_str),
                src.get("data").and_then(Value::as_str),
            )
        {
            out.push(ToolImage {
                mime: mime.to_owned(),
                data: data.to_owned(),
            });
        }
    }
    out
}

fn extract_result_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(arr) => arr
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        other => other.to_string(),
    }
}

/// Parser for Claude Code `--output-format stream-json --include-partial-messages`.
#[derive(Default)]
pub struct ClaudeParser {
    thinking_buf: String,
    thinking_started: Option<Instant>,
    text_buf: String,
}

impl StreamParser for ClaudeParser {
    #[allow(clippy::too_many_lines)]
    fn line(&mut self, line: &str) -> Vec<AgentEvent> {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        let mut events = Vec::new();
        match v.get("type").and_then(Value::as_str) {
            Some("system") => {
                if let Some(sid) = v.get("session_id").and_then(Value::as_str) {
                    events.push(AgentEvent::Session { id: sid.to_owned() });
                }
            }
            Some("stream_event") => {
                let ev = v.get("event").unwrap_or(&Value::Null);
                match ev.get("type").and_then(Value::as_str) {
                    Some("content_block_delta") => {
                        let delta = ev.get("delta").unwrap_or(&Value::Null);
                        match delta.get("type").and_then(Value::as_str) {
                            Some("thinking_delta") => {
                                if let Some(t) = delta.get("thinking").and_then(Value::as_str) {
                                    if self.thinking_started.is_none() {
                                        self.thinking_started = Some(Instant::now());
                                    }
                                    self.thinking_buf.push_str(t);
                                    events.push(AgentEvent::Thinking {
                                        text: self.thinking_buf.clone(),
                                    });
                                }
                            }
                            Some("text_delta") => {
                                if let Some(t) = delta.get("text").and_then(Value::as_str) {
                                    self.text_buf.push_str(t);
                                    events.push(AgentEvent::Delta {
                                        text: self.text_buf.clone(),
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                    Some("content_block_stop") => {
                        if let Some(started) = self.thinking_started.take() {
                            let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(0);
                            if self.thinking_buf.trim().is_empty() {
                                self.thinking_buf.clear();
                            } else {
                                events.push(AgentEvent::Thought {
                                    text: std::mem::take(&mut self.thinking_buf),
                                    ms,
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
            Some("assistant") => {
                if let Some(content) = v.pointer("/message/content").and_then(Value::as_array) {
                    for block in content {
                        match block.get("type").and_then(Value::as_str) {
                            Some("thinking") => {
                                let text = block
                                    .get("thinking")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .trim();
                                if !text.is_empty() && self.thinking_buf.is_empty() {
                                    events.push(AgentEvent::Thought {
                                        text: text.to_owned(),
                                        ms: 0,
                                    });
                                }
                            }
                            Some("text") => {
                                let text = block.get("text").and_then(Value::as_str).unwrap_or("");
                                if !text.trim().is_empty() {
                                    self.text_buf.clear();
                                    events.push(AgentEvent::Text {
                                        text: text.to_owned(),
                                    });
                                }
                            }
                            Some("tool_use") => {
                                let name =
                                    block.get("name").and_then(Value::as_str).unwrap_or("tool");
                                let input = block.get("input").unwrap_or(&Value::Null);
                                let call_id =
                                    block.get("id").and_then(Value::as_str).map(str::to_owned);
                                let detail = serde_json::to_string_pretty(input)
                                    .ok()
                                    .map(|s| clip(&s, 2000));
                                events.push(AgentEvent::Tool {
                                    text: tool_summary(name, input),
                                    detail,
                                    call_id,
                                    meta: extract_step_meta(name, input),
                                });
                            }
                            _ => {}
                        }
                    }
                }
            }
            Some("user") => {
                if let Some(content) = v.pointer("/message/content").and_then(Value::as_array) {
                    for block in content {
                        if block.get("type").and_then(Value::as_str) == Some("tool_result")
                            && let Some(call_id) = block.get("tool_use_id").and_then(Value::as_str)
                        {
                            let failed = block
                                .get("is_error")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            let inner = block.get("content").unwrap_or(&Value::Null);
                            events.push(AgentEvent::Result {
                                call_id: call_id.to_owned(),
                                text: clip(&extract_result_text(inner), 4000),
                                failed,
                                images: extract_result_images(inner),
                            });
                        }
                    }
                }
            }
            Some("result") => {
                let is_err = v.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                if let Some(text) = v.get("result").and_then(Value::as_str) {
                    if is_err {
                        events.push(AgentEvent::Error {
                            text: text.to_owned(),
                        });
                    } else if !text.trim().is_empty() {
                        events.push(AgentEvent::Final {
                            text: text.to_owned(),
                        });
                    }
                }
                events.push(AgentEvent::Turn {
                    ok: !is_err,
                    cost_usd: v.get("total_cost_usd").and_then(Value::as_f64),
                });
            }
            _ => {}
        }
        events
    }
}

/// Parser for Antigravity (`agy`) `--output-format stream-json`.
///
/// Understands the current (1.6.x) `init` / `step_update` / `result` stream and, for older builds,
/// the flat `thinking` / `text` / `tool_call` / `done` events.
#[derive(Default)]
pub struct AgyParser {
    thinking_buf: String,
    thinking_started: Option<Instant>,
    /// Streamed text of the `agent_response` steps still in progress, by step index.
    steps: std::collections::HashMap<u64, String>,
    /// Tool steps whose `Tool` event was already emitted.
    tools_seen: std::collections::HashSet<u64>,
}

impl AgyParser {
    /// One `step_update` of the current stream: assistant text deltas and tool calls.
    fn step_update(&mut self, step: &Value) -> Vec<AgentEvent> {
        let mut events = Vec::new();
        let idx = step.get("step_index").and_then(Value::as_u64).unwrap_or(0);
        let done = step.get("state").and_then(Value::as_str) == Some("DONE");
        match step.get("step_type").and_then(Value::as_str) {
            Some("agent_response") => {
                let buf = self.steps.entry(idx).or_default();
                if let Some(t) = step.get("text_delta").and_then(Value::as_str) {
                    buf.push_str(t);
                }
                if done {
                    let text = self.steps.remove(&idx).unwrap_or_default();
                    if !text.trim().is_empty() {
                        events.push(AgentEvent::Text {
                            text: text.trim().to_owned(),
                        });
                    }
                } else if !buf.trim().is_empty() {
                    events.push(AgentEvent::Delta { text: buf.clone() });
                }
            }
            Some("tool") => {
                let conv = step
                    .get("conversation_id")
                    .and_then(Value::as_str)
                    .unwrap_or("agy");
                let call_id = format!("{conv}:{idx}");
                let info = step.get("tool_info").unwrap_or(&Value::Null);
                let name = step
                    .get("tool_name")
                    .or_else(|| info.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("tool");
                let (name, input) =
                    unwrap_mcp_call(name, info.get("parameters").unwrap_or(&Value::Null));
                if self.tools_seen.insert(idx) {
                    events.push(AgentEvent::Tool {
                        text: tool_summary(name, input),
                        detail: serde_json::to_string_pretty(input)
                            .ok()
                            .map(|s| clip(&s, 2000)),
                        call_id: Some(call_id.clone()),
                        meta: extract_step_meta(name, input),
                    });
                }
                if done {
                    let output = info
                        .get("output")
                        .map(extract_result_text)
                        .unwrap_or_default();
                    let failed = output
                        .strip_prefix("Command exited with code ")
                        .is_some_and(|rest| !rest.starts_with('0'));
                    events.push(AgentEvent::Result {
                        call_id,
                        text: clip(&output, 4000),
                        failed,
                        images: Vec::new(),
                    });
                }
            }
            _ => {}
        }
        events
    }

    /// The closing `result` record: the reply, or the CLI's own error.
    fn result(res: &Value) -> Vec<AgentEvent> {
        if res.get("status").and_then(Value::as_str) == Some("SUCCESS") {
            let mut events = Vec::new();
            if let Some(text) = res.get("response").and_then(Value::as_str)
                && !text.trim().is_empty()
            {
                events.push(AgentEvent::Final {
                    text: text.trim().to_owned(),
                });
            }
            events.push(AgentEvent::Turn {
                ok: true,
                cost_usd: None,
            });
            return events;
        }
        let status = res
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        let text = res
            .get("error")
            .and_then(Value::as_str)
            .filter(|e| !e.trim().is_empty())
            .map_or_else(
                || format!("Antigravity finished with status {status}"),
                str::to_owned,
            );
        vec![
            AgentEvent::Error { text },
            AgentEvent::Turn {
                ok: false,
                cost_usd: None,
            },
        ]
    }
}

impl StreamParser for AgyParser {
    #[allow(clippy::too_many_lines)]
    fn line(&mut self, line: &str) -> Vec<AgentEvent> {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        let mut events = Vec::new();
        if let Some(cid) = v.get("conversation_id").and_then(Value::as_str) {
            events.push(AgentEvent::Session { id: cid.to_owned() });
        }
        match v.get("event").and_then(Value::as_str) {
            Some("step_update") => {
                if let Some(step) = v.get("step_update") {
                    events.extend(self.step_update(step));
                }
            }
            Some("result") => {
                if let Some(res) = v.get("result") {
                    if let Some(cid) = res
                        .get("conversation_id")
                        .and_then(Value::as_str)
                        .filter(|c| !c.is_empty())
                    {
                        events.push(AgentEvent::Session { id: cid.to_owned() });
                    }
                    events.extend(Self::result(res));
                }
            }
            Some("thinking") => {
                if let Some(t) = v.get("text").and_then(Value::as_str) {
                    if self.thinking_started.is_none() {
                        self.thinking_started = Some(Instant::now());
                    }
                    self.thinking_buf.push_str(t);
                    events.push(AgentEvent::Thinking {
                        text: self.thinking_buf.clone(),
                    });
                }
            }
            Some("thought") => {
                let text = v
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or(&self.thinking_buf)
                    .to_owned();
                let ms = v.get("ms").and_then(Value::as_u64).unwrap_or_else(|| {
                    self.thinking_started
                        .take()
                        .and_then(|s| u64::try_from(s.elapsed().as_millis()).ok())
                        .unwrap_or(0)
                });
                self.thinking_buf.clear();
                if !text.trim().is_empty() {
                    events.push(AgentEvent::Thought { text, ms });
                }
            }
            Some("text" | "assistant") => {
                if let Some(t) = v
                    .get("text")
                    .or_else(|| v.pointer("/message/content"))
                    .and_then(Value::as_str)
                    && !t.trim().is_empty()
                {
                    events.push(AgentEvent::Text { text: t.to_owned() });
                }
            }
            Some("tool_call") => {
                let name = v.get("name").and_then(Value::as_str).unwrap_or("tool");
                let input = v.get("input").unwrap_or(&Value::Null);
                let call_id = v.get("id").and_then(Value::as_str).map(str::to_owned);
                let detail = serde_json::to_string_pretty(input)
                    .ok()
                    .map(|s| clip(&s, 2000));
                events.push(AgentEvent::Tool {
                    text: tool_summary(name, input),
                    detail,
                    call_id,
                    meta: extract_step_meta(name, input),
                });
            }
            Some("tool_result") => {
                if let Some(call_id) = v.get("id").and_then(Value::as_str) {
                    let failed = v.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                    let text = v
                        .get("output")
                        .or_else(|| v.get("text"))
                        .map(extract_result_text)
                        .unwrap_or_default();
                    events.push(AgentEvent::Result {
                        call_id: call_id.to_owned(),
                        text: clip(&text, 4000),
                        failed,
                        images: Vec::new(),
                    });
                }
            }
            Some("error") => {
                if let Some(t) = v
                    .get("error")
                    .or_else(|| v.get("message"))
                    .and_then(Value::as_str)
                {
                    events.push(AgentEvent::Error { text: t.to_owned() });
                }
            }
            Some("done" | "turn_end") => {
                let ok = v.get("ok").and_then(Value::as_bool).unwrap_or(true);
                events.push(AgentEvent::Turn { ok, cost_usd: None });
            }
            _ => {}
        }
        events
    }
}

/// Parser for OpenAI Codex CLI `--json`.
#[derive(Default)]
pub struct CodexParser;

impl StreamParser for CodexParser {
    #[allow(clippy::too_many_lines)]
    fn line(&mut self, line: &str) -> Vec<AgentEvent> {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        let mut events = Vec::new();
        match v.get("type").and_then(Value::as_str) {
            Some("thread.started") => {
                if let Some(id) = v.get("thread_id").and_then(Value::as_str) {
                    events.push(AgentEvent::Session { id: id.to_owned() });
                }
            }
            Some("item.completed") => {
                let item = v.get("item").unwrap_or(&Value::Null);
                match item.get("type").and_then(Value::as_str) {
                    Some("reasoning") => {
                        if let Some(t) = item.get("text").and_then(Value::as_str)
                            && !t.trim().is_empty()
                        {
                            events.push(AgentEvent::Thought {
                                text: t.to_owned(),
                                ms: 0,
                            });
                        }
                    }
                    Some("agent_message") => {
                        if let Some(t) = item.get("text").and_then(Value::as_str)
                            && !t.trim().is_empty()
                        {
                            events.push(AgentEvent::Text { text: t.to_owned() });
                        }
                    }
                    Some("mcp_tool_call") => {
                        let name = item.get("tool").and_then(Value::as_str).unwrap_or("tool");
                        let input = item.get("arguments").unwrap_or(&Value::Null);
                        let call_id = item.get("id").and_then(Value::as_str).map(str::to_owned);
                        events.push(AgentEvent::Tool {
                            text: tool_summary(name, input),
                            detail: serde_json::to_string_pretty(input)
                                .ok()
                                .map(|s| clip(&s, 2000)),
                            call_id,
                            meta: extract_step_meta(name, input),
                        });
                    }
                    _ => {}
                }
            }
            Some("turn.completed") => {
                events.push(AgentEvent::Turn {
                    ok: true,
                    cost_usd: None,
                });
            }
            Some("turn.failed") => {
                let msg = v
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .unwrap_or("turn failed");
                events.push(AgentEvent::Error {
                    text: msg.to_owned(),
                });
                events.push(AgentEvent::Turn {
                    ok: false,
                    cost_usd: None,
                });
            }
            _ => {}
        }
        events
    }
}
