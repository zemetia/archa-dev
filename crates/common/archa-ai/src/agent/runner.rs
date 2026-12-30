//! Real CLI subprocess runner for Claude Code, Antigravity (`agy`), and Codex.
//!
//! Security guarantees:
//! - Webview IPC accepts only [`AgentCliRequest`] (no `bin`, `env`, `extra_args`, `mcp`, or free `cwd`).
//! - Binaries are resolved strictly on the Rust side from the fixed allowlist (`claude`/`agy`/`codex`).
//! - `env` keys and `mcp.env` keys are strictly allowlisted so API keys never leak into MCP configs.
//! - `extra_args` are forbidden; `cwd` is canonicalized and confined to `allowed_root`.
//! - Commands spawn directly via `std::process::Command` with separate argv elements (no shell).
//! - Host IDE `ORCA_*` variables are stripped (matching Electron's `runEnv`).
//! - All three adapters (`claude`, `agy`, `codex`) receive prompts via **stdin** (never argv),
//!   avoiding Windows `.cmd` `%VAR%` expansion and argv length limits.
//! - `stdin` is written on a dedicated thread so large prompts cannot deadlock against `stdout`/`stderr`.
//! - On timeout, the entire process tree is killed (`taskkill /PID <pid> /T /F` on Windows;
//!   `process_group(0)` + `kill -KILL -- -<pgid>` on Unix).
//! - The reader loop checks `child.try_wait()` so a grandchild holding stdout/stderr open after
//!   the child exits cannot trigger a false timeout.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::adapters::{AdapterId, parser_for};
use super::bin_resolve::find_bin;
use super::events::AgentEvent;
use super::images::{
    ChatImageInput, TempImageFiles, claude_multimodal_stdin, cleanup_orphan_image_files,
    format_image_paths_note, image_temp_dir, validate_chat_images, write_temp_images,
};
use super::prompts::{CORE_GUIDES, DESIGNER_PROMPT, agy_tools_note, claude_design_system};
use super::watchdog::{CancelToken, Watchdog, expiry_message, total_from_env};
use crate::{AiError, Result};

const PIPE_JOIN_TIMEOUT: Duration = Duration::from_secs(2);
/// How often the runner wakes to check the stop flag and the watchdog.
const POLL: Duration = Duration::from_millis(100);
const AGY_PREPARE_TIMEOUT: Duration = Duration::from_secs(30);
const AGY_CONFIG_READ_GRACE: Duration = Duration::from_secs(2);
const AGY_OUTPUT_CAPTURE_LIMIT: usize = 64 * 1024;
const ORPHAN_MCP_MAX_AGE: Duration = Duration::from_secs(3600);
/// Matches Electron's `MCP_TIMEOUT_MS` (11 min) so `wait_workers` can block without timing out.
const MCP_TIMEOUT_MS: &str = "660000";

const ALLOWED_ENV_KEYS: &[&str] = &[
    "ARCHA_DATA_DIR",
    "ARCHA_DOC_ID",
    "ARCHA_AGENT",
    "ARCHA_THREAD_ID",
    "ARCHA_RUN_ID",
    "NO_COLOR",
    "MCP_TOOL_TIMEOUT",
    "CLAUDE_CONFIG_DIR",
    "CODEX_HOME",
];

/// Strictly allowlisted env keys for MCP server configs (`mcp-<run_id>.json`, Codex `-c`, `agy mcp add`).
/// Prevents leaking provider API keys or secrets into per-run MCP config files.
const ALLOWED_MCP_ENV_KEYS: &[&str] = &[
    "ARCHA_DATA_DIR",
    "ARCHA_DOC_ID",
    "ARCHA_AGENT",
    "ARCHA_THREAD_ID",
    "ARCHA_RUN_ID",
    "NO_COLOR",
];

static AGY_REGISTERED_KEY: Mutex<Option<String>> = Mutex::new(None);

/// Restricted IPC request accepted from the webview/UI (`run_agent_cli`).
/// Deliberately omits `bin`, `env`, `extra_args`, `mcp`, and `cwd`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCliRequest {
    pub adapter: AdapterId,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// The model's fast mode (only honoured for models whose catalog entry has it).
    #[serde(default)]
    pub fast_mode: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    /// Images pasted into the chat composer (in 1-based `[Image #N]` badge order).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ChatImageInput>,
    /// Optional saved account id (or `"host"` for this computer's own login).
    #[serde(default, alias = "account", skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
}

/// MCP server registration config for a CLI run (resolved strictly on the Rust side).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpRunConfig {
    pub command: PathBuf,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<(String, String)>,
    /// Optional pre-written per-run MCP config JSON path (used by Claude `--mcp-config`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_file: Option<PathBuf>,
    /// Optional exact tool names exposed to Claude via `--allowedTools mcp__archadev__<tool>`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_tools: Vec<String>,
}

/// RAII guard for a per-run MCP config JSON file; removes the file when dropped.
pub struct TempMcpConfig {
    path: PathBuf,
}

impl TempMcpConfig {
    pub(super) fn from_path(path: PathBuf) -> Self {
        Self { path }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempMcpConfig {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Internal configuration for running an external agent CLI (`claude`, `agy`, or `codex`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CliRunConfig {
    pub adapter: AdapterId,
    /// Optional explicit binary path (internal/tests only; webview cannot supply this).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bin: Option<PathBuf>,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp: Option<McpRunConfig>,
    #[serde(default)]
    pub include_designer_prompt: bool,
    /// Claude Code fast mode, sent as `--settings {"fastMode":true}`.
    #[serde(default)]
    pub fast_mode: bool,
    /// When `true`, `agy_tools_note` includes web research / browser tool hints. Defaults to `false`
    /// to align with `DESIGNER_PROMPT`'s no-research rule unless the user explicitly requested research.
    #[serde(default)]
    pub research: bool,
    /// Optional pasted chat images (forwarded as multimodal stream-json for Claude, or temp files
    /// deleted on drop for `agy` and `codex`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ChatImageInput>,
}

/// Constructed command invocation (argv + optional stdin). Exposed so unit tests can verify injection safety.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltCliCommand {
    pub bin: PathBuf,
    pub args: Vec<String>,
    pub stdin: Option<String>,
}

/// Result returned once a CLI turn finishes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CliRunOutcome {
    pub exit_code: Option<i32>,
    pub session_id: Option<String>,
    pub final_text: String,
    pub failed: bool,
    pub timed_out: bool,
    /// The user stopped the run (not a failure).
    #[serde(default)]
    pub stopped: bool,
    pub stderr: String,
    pub events: Vec<AgentEvent>,
}

fn clean_opt(opt: Option<&str>) -> Option<&str> {
    opt.map(str::trim).filter(|s| !s.is_empty())
}

fn validate_identifier(label: &str, value: &str) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(AiError::Agent(format!("{label} cannot be empty")));
    }
    if trimmed.len() > 128 || trimmed.starts_with('-') {
        return Err(AiError::Agent(format!("invalid {label}: {trimmed}")));
    }
    if !trimmed.bytes().all(|b| {
        b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'.' | b'_' | b'-' | b':' | b'/' | b'[' | b']' | b'@' | b'+'
            )
    }) {
        return Err(AiError::Agent(format!(
            "{label} contains disallowed characters"
        )));
    }
    Ok(trimmed.to_owned())
}

/// Validates an environment variable key against the fixed allowlist.
pub fn validate_env_key(key: &str) -> Result<()> {
    if ALLOWED_ENV_KEYS.contains(&key) {
        Ok(())
    } else {
        Err(AiError::Agent(format!(
            "environment variable `{key}` is not allowed"
        )))
    }
}

/// Validates an MCP server environment variable key against the strict allowlist (never API keys).
pub fn validate_mcp_env_key(key: &str) -> Result<()> {
    if ALLOWED_MCP_ENV_KEYS.contains(&key) {
        Ok(())
    } else {
        Err(AiError::Agent(format!(
            "MCP environment variable `{key}` is not allowed"
        )))
    }
}

/// Validates a working directory is canonicalized inside `allowed_root`.
pub fn validate_cwd(cwd: &Path, allowed_root: &Path) -> Result<PathBuf> {
    let root = allowed_root
        .canonicalize()
        .map_err(|e| AiError::Agent(format!("invalid workspace root: {e}")))?;
    let target = cwd
        .canonicalize()
        .map_err(|e| AiError::Agent(format!("invalid working directory: {e}")))?;
    if !target.is_dir() {
        return Err(AiError::Agent(
            "working directory is not a directory".to_owned(),
        ));
    }
    if !target.starts_with(&root) {
        return Err(AiError::Agent(
            "working directory must be inside the allowed workspace".to_owned(),
        ));
    }
    Ok(target)
}

/// Validates a binary path matches the allowlisted adapter name (`claude`, `agy`, or `codex`).
pub fn validate_bin_for_adapter(adapter: AdapterId, bin: &Path) -> Result<()> {
    let stem = bin
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if stem == adapter.bin() {
        Ok(())
    } else {
        Err(AiError::Agent(format!(
            "binary `{}` is not allowed for adapter `{}`",
            bin.display(),
            adapter.bin()
        )))
    }
}

/// Locates the `archa-mcp` binary inside `dir`: exact name first, then target-triple sidecar name.
fn find_mcp_bin_in_dir(dir: &Path) -> Option<PathBuf> {
    let (exact, prefix, suffix) = if cfg!(windows) {
        ("archa-mcp.exe", "archa-mcp-", ".exe")
    } else {
        ("archa-mcp", "archa-mcp-", "")
    };
    let sibling = dir.join(exact);
    if sibling.is_file() {
        return Some(sibling);
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if let Some(name) = path.file_name().and_then(|n| n.to_str())
            && name.starts_with(prefix)
            && name.ends_with(suffix)
        {
            return Some(path);
        }
    }
    None
}

/// Locates the `archa-mcp` binary: sibling of the running executable first, then `PATH`.
#[must_use]
pub fn find_mcp_bin() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
        && let Some(found) = find_mcp_bin_in_dir(dir)
    {
        return Some(found);
    }
    find_bin("archa-mcp")
}

/// Returns the dedicated temp directory for per-run MCP config files (`<temp_dir>/archadev-mcp`).
#[must_use]
pub fn mcp_temp_dir() -> PathBuf {
    std::env::temp_dir().join("archadev-mcp")
}

/// Removes orphaned `mcp-*.json` files older than one hour from `dir` (best-effort, ignores errors).
pub fn cleanup_orphan_mcp_configs(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with("mcp-")
            || !Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        {
            continue;
        }
        let is_stale = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > ORPHAN_MCP_MAX_AGE);
        if is_stale {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Ensures `dir` exists and, on Unix, has owner-only permissions (`0700`).
pub(super) fn ensure_private_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)
        .map_err(|e| AiError::Agent(format!("create MCP config dir: {e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| AiError::Agent(format!("chmod MCP config dir: {e}")))?;
    }
    Ok(())
}

/// Writes a per-run MCP config JSON file (`mcp-<run_id>.json`) with mode `0600` on Unix.
/// The parent directory is also created/restricted to mode `0700` on Unix.
/// Only allowlisted MCP environment keys are written so API keys are never leaked.
pub fn write_mcp_config_file(
    dir: &Path,
    run_id: &str,
    mcp: &McpRunConfig,
) -> Result<TempMcpConfig> {
    let mut env_obj = Map::new();
    for (k, v) in &mcp.env {
        validate_mcp_env_key(k)?;
        env_obj.insert(k.clone(), Value::String(v.clone()));
    }
    let body = json!({
        "mcpServers": {
            "archadev": {
                "command": mcp.command.to_string_lossy(),
                "args": mcp.args,
                "env": Value::Object(env_obj),
            }
        }
    });
    let safe_id = validate_identifier("run_id", run_id)?;
    ensure_private_dir(dir)?;
    let path = dir.join(format!("mcp-{safe_id}.json"));
    let json_bytes = serde_json::to_vec_pretty(&body)
        .map_err(|e| AiError::Agent(format!("serialize MCP config: {e}")))?;

    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(&path)
        .map_err(|e| AiError::Agent(format!("write MCP config: {e}")))?;
    file.write_all(&json_bytes)
        .map_err(|e| AiError::Agent(format!("write MCP config: {e}")))?;
    Ok(TempMcpConfig { path })
}

/// Registers (or refreshes) the `archadev` MCP server with Antigravity (`agy mcp add ...`).
/// Serialized with `AGY_REGISTERED_KEY` so parallel runs with different `ARCHA_DOC_ID` /
/// `ARCHA_THREAD_ID` do not interleave registration with each other.
pub fn prepare_agy_mcp(bin: &Path, mcp: &McpRunConfig) -> Result<()> {
    let mut guard = AGY_REGISTERED_KEY
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    prepare_agy_mcp_locked(&mut guard, bin, mcp)
}

fn drain_pipe_capped<R: std::io::Read + Send + 'static>(
    pipe: Option<R>,
    limit: usize,
) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut kept = Vec::new();
        if let Some(mut reader) = pipe {
            let mut buf = [0u8; 4096];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                if kept.len() < limit {
                    let take = (limit - kept.len()).min(n);
                    kept.extend_from_slice(&buf[..take]);
                }
            }
        }
        String::from_utf8_lossy(&kept).into_owned()
    })
}

fn prepare_agy_mcp_locked(
    cached: &mut Option<String>,
    bin: &Path,
    mcp: &McpRunConfig,
) -> Result<()> {
    for (k, _) in &mcp.env {
        validate_mcp_env_key(k)?;
    }
    let mut agy_args = mcp.args.clone();
    if !agy_args.iter().any(|a| a == "--agent") {
        agy_args.push("--agent".to_owned());
        agy_args.push("agy".to_owned());
    }
    let cache_key =
        serde_json::to_string(&(bin, &mcp.command, &agy_args, &mcp.env)).unwrap_or_default();
    if cached.as_deref() == Some(cache_key.as_str()) {
        return Ok(());
    }

    let mut argv: Vec<String> = vec!["mcp".to_owned(), "add".to_owned()];
    for (k, v) in &mcp.env {
        argv.push("--env".to_owned());
        argv.push(format!("{k}={v}"));
    }
    argv.extend(["archadev".to_owned(), "--".to_owned()]);
    argv.push(mcp.command.to_string_lossy().into_owned());
    argv.extend(agy_args);
    let mut cmd = super::win_spawn::command(bin, &argv).map_err(AiError::Agent)?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, _) in std::env::vars() {
        if k.len() >= 5 && k[..5].eq_ignore_ascii_case("ORCA_") {
            cmd.env_remove(&k);
        }
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| AiError::Agent(format!("Could not run agy mcp add: {e}")))?;
    // Drain stdout and stderr concurrently so noisy output (>64 KiB) never blocks the child on a full pipe.
    let stdout_handle = drain_pipe_capped(child.stdout.take(), AGY_OUTPUT_CAPTURE_LIMIT);
    let stderr_handle = drain_pipe_capped(child.stderr.take(), AGY_OUTPUT_CAPTURE_LIMIT);
    let deadline = Instant::now() + AGY_PREPARE_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {
                if Instant::now() >= deadline {
                    kill_process_tree(&mut child);
                    let _ = child.wait();
                    let _ = stdout_handle.join();
                    let _ = stderr_handle.join();
                    return Err(AiError::Agent(
                        "Timed out registering the ArchaDev MCP server with agy".to_owned(),
                    ));
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                kill_process_tree(&mut child);
                let _ = child.wait();
                let _ = stdout_handle.join();
                let _ = stderr_handle.join();
                return Err(AiError::Agent(format!(
                    "Failed waiting for agy mcp add: {e}"
                )));
            }
        }
    };
    let _stdout = stdout_handle.join().unwrap_or_default();
    let stderr = stderr_handle.join().unwrap_or_default();
    if !status.success() {
        let detail = stderr.trim();
        return Err(AiError::Agent(format!(
            "Could not register the ArchaDev MCP server with agy: {detail}"
        )));
    }
    *cached = Some(cache_key);
    Ok(())
}

/// Converts an untrusted IPC [`AgentCliRequest`] into a validated [`CliRunConfig`].
pub fn resolve_cli_request(
    req: &AgentCliRequest,
    data_dir: Option<&Path>,
    allowed_root: Option<&Path>,
) -> Result<CliRunConfig> {
    if req.prompt.trim().is_empty() {
        return Err(AiError::EmptyRequest);
    }
    let model = match clean_opt(req.model.as_deref()) {
        Some(m) => Some(validate_identifier("model", m)?),
        None => None,
    };
    let session_id = match clean_opt(req.session_id.as_deref()) {
        Some(s) => Some(validate_identifier("session_id", s)?),
        None => None,
    };
    let effort = match clean_opt(req.effort.as_deref()) {
        Some(e) => Some(validate_identifier("effort", e)?),
        None => None,
    };
    let run_id = match clean_opt(req.run_id.as_deref()) {
        Some(r) => Some(validate_identifier("run_id", r)?),
        None => None,
    };
    let doc_id = match clean_opt(req.doc_id.as_deref()) {
        Some(d) => Some(validate_identifier("doc_id", d)?),
        None => None,
    };
    let mut env = vec![
        ("ARCHA_AGENT".to_owned(), req.adapter.bin().to_owned()),
        ("NO_COLOR".to_owned(), "1".to_owned()),
        ("MCP_TOOL_TIMEOUT".to_owned(), MCP_TIMEOUT_MS.to_owned()),
    ];
    if let Some(rid) = &run_id {
        env.push(("ARCHA_RUN_ID".to_owned(), rid.clone()));
    }
    if let Some(dir) = data_dir {
        env.push((
            "ARCHA_DATA_DIR".to_owned(),
            dir.to_string_lossy().into_owned(),
        ));
    }
    if let Some(doc) = &doc_id {
        env.push(("ARCHA_DOC_ID".to_owned(), doc.clone()));
    }
    let cwd = match (data_dir, allowed_root) {
        (Some(d), Some(root)) if d.exists() && root.exists() => Some(validate_cwd(d, root)?),
        _ => None,
    };
    let timeout_ms = req.timeout_ms.map(|ms| ms.clamp(1_000, 3_600_000));
    Ok(CliRunConfig {
        adapter: req.adapter,
        bin: None,
        prompt: req.prompt.clone(),
        model,
        session_id,
        effort,
        cwd,
        env,
        extra_args: Vec::new(),
        timeout_ms: timeout_ms.or(Some(300_000)),
        mcp: None,
        include_designer_prompt: true,
        fast_mode: req.fast_mode,
        research: false,
        images: req.images.clone(),
    })
}

/// Builds the exact argv and stdin payload for an adapter without involving any shell.
/// All three adapters receive the prompt over **stdin** (never argv).
pub fn build_cli_command(cfg: &CliRunConfig) -> Result<BuiltCliCommand> {
    build_cli_command_with_image_paths(cfg, &[])
}

#[allow(clippy::too_many_lines)]
pub(super) fn build_cli_command_with_image_paths(
    cfg: &CliRunConfig,
    image_paths: &[PathBuf],
) -> Result<BuiltCliCommand> {
    let bin = match &cfg.bin {
        Some(p) => {
            validate_bin_for_adapter(cfg.adapter, p)?;
            p.clone()
        }
        None => find_bin(cfg.adapter.bin()).ok_or_else(|| {
            AiError::Agent(format!(
                "{} CLI (`{}`) was not found on PATH",
                cfg.adapter.label(),
                cfg.adapter.bin()
            ))
        })?,
    };
    for (k, _) in &cfg.env {
        validate_env_key(k)?;
    }
    if !cfg.extra_args.is_empty() {
        return Err(AiError::Agent(
            "extra_args are not permitted in agent CLI runs".to_owned(),
        ));
    }
    if let Some(mcp) = &cfg.mcp {
        for (k, _) in &mcp.env {
            validate_mcp_env_key(k)?;
        }
    }

    let mut args = Vec::new();
    let stdin = match cfg.adapter {
        AdapterId::Claude => {
            args.extend(
                [
                    "-p",
                    "--output-format",
                    "stream-json",
                    "--verbose",
                    "--include-partial-messages",
                ]
                .into_iter()
                .map(str::to_owned),
            );
            if let Some(mcp) = &cfg.mcp {
                if let Some(config_file) = &mcp.config_file {
                    args.push("--mcp-config".to_owned());
                    args.push(config_file.to_string_lossy().into_owned());
                    args.push("--strict-mcp-config".to_owned());
                }
                let allowed = if mcp.allowed_tools.is_empty() {
                    "mcp__archadev".to_owned()
                } else {
                    mcp.allowed_tools
                        .iter()
                        .map(|t| format!("mcp__archadev__{t}"))
                        .collect::<Vec<_>>()
                        .join(",")
                };
                args.push("--allowedTools".to_owned());
                args.push(allowed);
            }
            if cfg.include_designer_prompt {
                // Match Electron 1.20.0 `claudeArgs`: adaptive summarized thinking, no user hooks,
                // built-in coding tools switched off, and our full design system prompt.
                args.extend(
                    [
                        "--thinking",
                        "adaptive",
                        "--thinking-display",
                        "summarized",
                        "--setting-sources",
                        "project,local",
                        "--tools",
                        "",
                        "--system-prompt",
                    ]
                    .into_iter()
                    .map(str::to_owned),
                );
                args.push(claude_design_system());
            }
            if let Some(model) = clean_opt(cfg.model.as_deref()) {
                args.push("--model".to_owned());
                args.push(validate_identifier("model", model)?);
            }
            if let Some(sid) = clean_opt(cfg.session_id.as_deref()) {
                args.push("--resume".to_owned());
                args.push(validate_identifier("session_id", sid)?);
            }
            if let Some(effort) = clean_opt(cfg.effort.as_deref()) {
                args.push("--effort".to_owned());
                args.push(validate_identifier("effort", effort)?);
            }
            if cfg.fast_mode {
                args.push("--settings".to_owned());
                args.push(r#"{"fastMode":true}"#.to_owned());
            }
            if cfg.images.is_empty() {
                Some(cfg.prompt.clone())
            } else {
                let validated = validate_chat_images(&cfg.images)?;
                args.push("--input-format".to_owned());
                args.push("stream-json".to_owned());
                Some(claude_multimodal_stdin(&cfg.prompt, &validated))
            }
        }
        AdapterId::Agy => {
            // Stream-json stdin avoids Windows `.cmd` shim `%VAR%` expansion and argv length limits.
            args.extend(
                [
                    "--dangerously-skip-permissions",
                    "--disable-slash-commands",
                    "--input-format",
                    "stream-json",
                    "--output-format",
                    "stream-json",
                    "--print-timeout",
                    "30m",
                ]
                .into_iter()
                .map(str::to_owned),
            );
            if let Some(model) = clean_opt(cfg.model.as_deref()) {
                args.push("--model".to_owned());
                args.push(validate_identifier("model", model)?);
            }
            if let Some(sid) = clean_opt(cfg.session_id.as_deref()) {
                args.push("--conversation".to_owned());
                args.push(validate_identifier("session_id", sid)?);
            }
            args.push("-p=".to_owned());
            let image_note = format_image_paths_note(AdapterId::Agy, image_paths);
            let prompt_with_images = if image_note.is_empty() {
                cfg.prompt.clone()
            } else {
                format!("{}\n\n{image_note}", cfg.prompt)
            };
            let content = if cfg.include_designer_prompt {
                let tool_names = cfg
                    .mcp
                    .as_ref()
                    .map_or(&[][..], |m| m.allowed_tools.as_slice());
                let note = agy_tools_note(cfg.research, tool_names);
                if clean_opt(cfg.session_id.as_deref()).is_none() {
                    format!(
                        "{DESIGNER_PROMPT}\n\n{CORE_GUIDES}\n\n{note}\n\n---\n{prompt_with_images}"
                    )
                } else {
                    format!("{note}\n\n---\n{prompt_with_images}")
                }
            } else {
                prompt_with_images
            };
            let ndjson = json!({ "event": "user", "message": { "content": content } });
            Some(format!("{ndjson}\n"))
        }
        AdapterId::Codex => {
            args.extend(
                ["exec", "--json", "--full-auto", "--skip-git-repo-check"]
                    .into_iter()
                    .map(str::to_owned),
            );
            if let Some(mcp) = &cfg.mcp {
                let toml_cmd = serde_json::to_string(&mcp.command.to_string_lossy())
                    .unwrap_or_else(|_| "\"archa-mcp\"".to_owned());
                let toml_args =
                    serde_json::to_string(&mcp.args).unwrap_or_else(|_| "[]".to_owned());
                args.push("-c".to_owned());
                args.push(format!("mcp_servers.archadev.command={toml_cmd}"));
                args.push("-c".to_owned());
                args.push(format!("mcp_servers.archadev.args={toml_args}"));
                for (k, v) in &mcp.env {
                    let toml_val = serde_json::to_string(v).unwrap_or_else(|_| "\"\"".to_owned());
                    args.push("-c".to_owned());
                    args.push(format!("mcp_servers.archadev.env.{k}={toml_val}"));
                }
                args.push("-c".to_owned());
                args.push("mcp_servers.archadev.tool_timeout_sec=660".to_owned());
            }
            if let Some(model) = clean_opt(cfg.model.as_deref()) {
                args.push("--model".to_owned());
                args.push(validate_identifier("model", model)?);
            }
            if let Some(effort) = clean_opt(cfg.effort.as_deref()) {
                let val = validate_identifier("effort", effort)?;
                let toml_val = serde_json::to_string(&val).unwrap_or_else(|_| format!("\"{val}\""));
                args.push("-c".to_owned());
                args.push(format!("model_reasoning_effort={toml_val}"));
            }
            if let Some(sid) = clean_opt(cfg.session_id.as_deref()) {
                args.push("resume".to_owned());
                args.push(validate_identifier("session_id", sid)?);
            }
            for path in image_paths {
                args.push("--image".to_owned());
                args.push(path.to_string_lossy().into_owned());
            }
            args.push("-".to_owned());
            let image_note = format_image_paths_note(AdapterId::Codex, image_paths);
            let prompt_with_images = if image_note.is_empty() {
                cfg.prompt.clone()
            } else {
                format!("{}\n\n{image_note}", cfg.prompt)
            };
            let prompt =
                if cfg.include_designer_prompt && clean_opt(cfg.session_id.as_deref()).is_none() {
                    format!("{DESIGNER_PROMPT}\n\n{CORE_GUIDES}\n\n---\n{prompt_with_images}")
                } else {
                    prompt_with_images
                };
            Some(prompt)
        }
    };

    Ok(BuiltCliCommand { bin, args, stdin })
}

/// Kills the child process and its descendants (entire process tree on Windows via `taskkill /T /F`,
/// and process group via `kill -KILL -- -<pgid>` on Unix).
pub(super) fn kill_process_tree(child: &mut Child) {
    let pid = child.id();
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    #[cfg(unix)]
    {
        // Child was spawned with `process_group(0)`, so its PGID equals `pid`.
        let pgid = format!("-{pid}");
        let _ = Command::new("kill")
            .args(["-KILL", "--", &pgid])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}

/// Explains a CLI run that ended without any reply or error event (a failing exit code, or a clean
/// exit that produced nothing, e.g. an unrecognised stream format).
fn silent_exit_message(adapter: AdapterId, exit_code: Option<i32>, stderr: &str) -> String {
    let label = adapter.label();
    let detail = stderr.trim();
    let detail = if detail.chars().count() > 1_500 {
        let tail: String = detail
            .chars()
            .rev()
            .take(1_500)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        format!("…{tail}")
    } else {
        detail.to_owned()
    };
    let hint = format!(
        "Check that `{}` is signed in (run `{}` in a terminal once) and that the selected model is valid.",
        adapter.bin(),
        adapter.bin()
    );
    let message = match exit_code {
        Some(0) => format!("{label} finished without a reply (exit code 0). {hint}"),
        Some(code) => format!("{label} exited with code {code} and no reply. {hint}"),
        None => format!("{label} was stopped before it replied. {hint}"),
    };
    if detail.is_empty() {
        message
    } else {
        format!(
            "{message}

{detail}"
        )
    }
}

/// Spawns the configured CLI, registers/writes per-run MCP config if configured,
/// streams parsed [`AgentEvent`] items live via `on_event`, and enforces timeout.
pub fn spawn_and_stream<F>(cfg: &CliRunConfig, on_event: F) -> Result<CliRunOutcome>
where
    F: FnMut(&AgentEvent),
{
    spawn_and_stream_cancellable(cfg, &CancelToken::new(), on_event)
}

/// Like [`spawn_and_stream`], but `cancel` ends the run (whole process tree) when set.
pub fn spawn_and_stream_cancellable<F>(
    cfg: &CliRunConfig,
    cancel: &CancelToken,
    mut on_event: F,
) -> Result<CliRunOutcome>
where
    F: FnMut(&AgentEvent),
{
    let mut effective_cfg = cfg.clone();
    let mut _temp_mcp: Option<TempMcpConfig> = None;
    let temp_images: Option<TempImageFiles> = match cfg.adapter {
        AdapterId::Agy | AdapterId::Codex if !cfg.images.is_empty() => {
            let validated = validate_chat_images(&cfg.images)?;
            let dir = image_temp_dir();
            cleanup_orphan_image_files(&dir);
            let run_id = Uuid::new_v4().simple().to_string();
            Some(write_temp_images(&dir, &run_id, &validated)?)
        }
        _ => None,
    };
    let image_paths: &[PathBuf] = temp_images.as_ref().map_or(&[], TempImageFiles::paths);

    if let Some(mcp) = &cfg.mcp {
        match cfg.adapter {
            AdapterId::Claude => {
                if mcp.config_file.is_none() {
                    let dir = mcp_temp_dir();
                    cleanup_orphan_mcp_configs(&dir);
                    let run_id = Uuid::new_v4().simple().to_string();
                    let guard = write_mcp_config_file(&dir, &run_id, mcp)?;
                    if let Some(eff_mcp) = effective_cfg.mcp.as_mut() {
                        eff_mcp.config_file = Some(guard.path().to_path_buf());
                    }
                    _temp_mcp = Some(guard);
                }
            }
            AdapterId::Agy => {
                let bin = match &cfg.bin {
                    Some(p) => {
                        validate_bin_for_adapter(cfg.adapter, p)?;
                        p.clone()
                    }
                    None => find_bin(cfg.adapter.bin()).ok_or_else(|| {
                        AiError::Agent(format!(
                            "{} CLI (`{}`) was not found on PATH",
                            cfg.adapter.label(),
                            cfg.adapter.bin()
                        ))
                    })?,
                };
                // Hold the global lock across `prepare_agy_mcp_locked`, `Command::spawn`, and
                // until `agy` starts emitting stdout (or exits / `AGY_CONFIG_READ_GRACE` elapses),
                // so a parallel `agy` run cannot overwrite the global MCP config while this process
                // is still reading it during startup.
                let mut agy_guard = AGY_REGISTERED_KEY
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                prepare_agy_mcp_locked(&mut agy_guard, &bin, mcp)?;
                let built = build_cli_command_with_image_paths(&effective_cfg, image_paths)?;
                return spawn_built_and_stream_with_guard(
                    effective_cfg.adapter,
                    &built,
                    effective_cfg.cwd.as_deref(),
                    &effective_cfg.env,
                    effective_cfg.timeout_ms,
                    cancel,
                    &mut on_event,
                    Some(agy_guard),
                );
            }
            AdapterId::Codex => {}
        }
    }

    let mut built = build_cli_command_with_image_paths(&effective_cfg, image_paths)?;
    let _prompt_file = if effective_cfg.adapter == AdapterId::Claude {
        let run_id = Uuid::new_v4().simple().to_string();
        super::prompt_file::externalize_system_prompt(&mut built, &mcp_temp_dir(), &run_id)?
    } else {
        None
    };
    spawn_built_and_stream_cancellable(
        effective_cfg.adapter,
        &built,
        effective_cfg.cwd.as_deref(),
        &effective_cfg.env,
        effective_cfg.timeout_ms,
        cancel,
        &mut on_event,
    )
}

/// Low-level subprocess streamer used by [`spawn_and_stream`] and integration tests with fake CLIs.
///
/// - Writes `stdin` on a separate thread concurrently with draining `stdout`/`stderr`.
/// - Checks `child.try_wait()` so grandchildren holding pipes open do not trigger false timeouts.
/// - Kills the full process tree on timeout and waits on reader threads with a bounded timeout.
pub fn spawn_built_and_stream(
    adapter: AdapterId,
    built: &BuiltCliCommand,
    cwd: Option<&Path>,
    env: &[(String, String)],
    timeout_ms: Option<u64>,
    on_event: &mut dyn FnMut(&AgentEvent),
) -> Result<CliRunOutcome> {
    spawn_built_and_stream_cancellable(
        adapter,
        built,
        cwd,
        env,
        timeout_ms,
        &CancelToken::new(),
        on_event,
    )
}

/// [`spawn_built_and_stream`] with a stop flag. `timeout_ms` is the **idle** limit (silence);
/// the hard total cap comes from [`total_from_env`].
pub fn spawn_built_and_stream_cancellable(
    adapter: AdapterId,
    built: &BuiltCliCommand,
    cwd: Option<&Path>,
    env: &[(String, String)],
    timeout_ms: Option<u64>,
    cancel: &CancelToken,
    on_event: &mut dyn FnMut(&AgentEvent),
) -> Result<CliRunOutcome> {
    spawn_built_and_stream_with_guard(adapter, built, cwd, env, timeout_ms, cancel, on_event, None)
}

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
fn spawn_built_and_stream_with_guard(
    adapter: AdapterId,
    built: &BuiltCliCommand,
    cwd: Option<&Path>,
    env: &[(String, String)],
    timeout_ms: Option<u64>,
    cancel: &CancelToken,
    on_event: &mut dyn FnMut(&AgentEvent),
    spawn_lock: Option<std::sync::MutexGuard<'static, Option<String>>>,
) -> Result<CliRunOutcome> {
    let mut cmd = super::win_spawn::command(&built.bin, &built.args).map_err(AiError::Agent)?;
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    // Strip host IDE ORCA_* variables (matching Electron's runEnv).
    for (k, _) in std::env::vars() {
        if k.len() >= 5 && k[..5].eq_ignore_ascii_case("ORCA_") {
            cmd.env_remove(&k);
        }
    }
    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().map_err(|e| {
        AiError::Agent(format!(
            "failed to spawn {} (`{}`): {e}",
            adapter.label(),
            built.bin.display()
        ))
    })?;
    // Keep `spawn_lock` until the first stdout line arrives, the child exits, or
    // `AGY_CONFIG_READ_GRACE` elapses so `agy` finishes reading its global MCP config
    // before another parallel run can overwrite it.
    let mut spawn_lock = spawn_lock;
    let spawn_lock_deadline = spawn_lock
        .as_ref()
        .map(|_| Instant::now() + AGY_CONFIG_READ_GRACE);

    // Write stdin on a dedicated thread so large prompts never deadlock against full stdout/stderr pipes.
    let stdin_pipe = child.stdin.take();
    let stdin_payload = built.stdin.clone();
    let stdin_handle = thread::spawn(move || {
        if let Some(mut pipe) = stdin_pipe {
            if let Some(payload) = stdin_payload {
                let _ = pipe.write_all(payload.as_bytes());
            }
            drop(pipe);
        }
    });

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AiError::Agent("failed to capture CLI stdout".to_owned()))?;
    let stderr = child.stderr.take();

    let (stderr_tx, stderr_rx) = mpsc::channel::<String>();
    let _stderr_handle = thread::spawn(move || {
        let mut out = String::new();
        if let Some(pipe) = stderr {
            for line in BufReader::new(pipe)
                .lines()
                .map_while(std::result::Result::ok)
            {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(&line);
            }
        }
        let _ = stderr_tx.send(out);
    });

    let (tx, rx) = mpsc::channel::<String>();
    let (stdout_done_tx, stdout_done_rx) = mpsc::channel::<()>();
    let _stdout_handle = thread::spawn(move || {
        for line in BufReader::new(stdout)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if tx.send(line).is_err() {
                break;
            }
        }
        let _ = stdout_done_tx.send(());
    });

    let mut parser = parser_for(adapter);
    let mut events = Vec::new();
    let mut session_id = None;
    let mut last_text = String::new();
    let mut final_text = String::new();
    let mut failed = false;
    let mut timed_out = false;
    let mut saw_reply = false;
    let mut saw_activity = false;
    let mut saw_error = false;
    let mut watchdog = Watchdog::new(
        timeout_ms.map(Duration::from_millis),
        total_from_env(),
        Instant::now(),
    );
    let mut last_step: Option<String> = None;
    let mut stopped = false;
    let mut child_exit: Option<std::process::ExitStatus> = None;
    let mut exit_grace_deadline: Option<Instant> = None;

    let mut handle_line = |line: &str| {
        for ev in parser.line(line) {
            match &ev {
                AgentEvent::Session { id } => session_id = Some(id.clone()),
                AgentEvent::Text { text } => {
                    saw_reply = true;
                    text.clone_into(&mut last_text);
                }
                AgentEvent::Final { text } => {
                    saw_reply = true;
                    text.clone_into(&mut final_text);
                }
                AgentEvent::Error { .. } => {
                    saw_error = true;
                    failed = true;
                }
                AgentEvent::Turn { ok: false, .. } => failed = true,
                // Tool work and a successful turn prove a legitimate run even without closing text.
                AgentEvent::Tool { text, .. } => {
                    saw_activity = true;
                    last_step = Some(text.clone());
                }
                AgentEvent::Result { .. } | AgentEvent::Turn { .. } => {
                    saw_activity = true;
                }
                _ => {}
            }
            on_event(&ev);
            events.push(ev);
        }
    };

    loop {
        if spawn_lock.is_some() && spawn_lock_deadline.is_some_and(|d| Instant::now() >= d) {
            spawn_lock = None;
        }
        if child_exit.is_none()
            && let Ok(Some(status)) = child.try_wait()
        {
            spawn_lock = None;
            child_exit = Some(status);
            exit_grace_deadline = Some(Instant::now() + PIPE_JOIN_TIMEOUT);
        }

        let wait = if let Some(grace) = exit_grace_deadline {
            // Once the direct child exits, allow a short grace window (`PIPE_JOIN_TIMEOUT`) to
            // drain any final buffered output, then break without killing detached grandchildren
            // or reporting a false timeout. Any grandchild that inherited stdout/stderr stays
            // orphaned by design so a successful CLI exit cannot hang the runner.
            if let Some(rem) = grace.checked_duration_since(Instant::now()) {
                rem.min(Duration::from_millis(50))
            } else {
                while let Ok(line) = rx.try_recv() {
                    handle_line(&line);
                }
                break;
            }
        } else if cancel.is_cancelled() {
            stopped = true;
            kill_process_tree(&mut child);
            break;
        } else if let Some(why) = watchdog.expired(Instant::now()) {
            // Re-check exit one last time right before declaring a hang.
            if let Ok(Some(status)) = child.try_wait() {
                child_exit = Some(status);
                exit_grace_deadline = Some(Instant::now() + PIPE_JOIN_TIMEOUT);
                continue;
            }
            timed_out = true;
            failed = true;
            kill_process_tree(&mut child);
            let ev = AgentEvent::Error {
                text: expiry_message(adapter.label(), why, last_step.as_deref()),
            };
            on_event(&ev);
            events.push(ev);
            break;
        } else {
            watchdog
                .next_check(Instant::now())
                .map_or(POLL, |d| d.min(POLL))
        };

        match rx.recv_timeout(wait) {
            Ok(line) => {
                spawn_lock = None;
                watchdog.touch(Instant::now());
                handle_line(&line);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                spawn_lock = None;
                break;
            }
        }
    }

    drop(spawn_lock);
    drop(rx);
    let _ = stdin_handle.join();
    let status = child_exit.or_else(|| child.wait().ok());
    let exit_code = status.and_then(|s| s.code());
    // Bounded join so a grandchild holding stdout/stderr open cannot hang us indefinitely.
    let _ = stdout_done_rx.recv_timeout(PIPE_JOIN_TIMEOUT);
    // Never show keys, tokens or the user's home path from CLI stderr.
    let stderr_text = super::redact::redact(
        &stderr_rx
            .recv_timeout(PIPE_JOIN_TIMEOUT)
            .unwrap_or_default(),
    );

    if !timed_out && !stopped && status.is_some_and(|s| !s.success()) {
        failed = true;
    }
    if final_text.is_empty() {
        final_text = last_text;
    }
    // A run must never end silently: without a reply and without the CLI's own error, say why.
    let clean_exit = exit_code == Some(0);
    if !timed_out && !stopped && !saw_error && !saw_reply && (!saw_activity || !clean_exit) {
        failed = true;
        let ev = AgentEvent::Error {
            text: silent_exit_message(adapter, exit_code, &stderr_text),
        };
        on_event(&ev);
        events.push(ev);
    }

    Ok(CliRunOutcome {
        exit_code,
        session_id,
        final_text,
        failed,
        timed_out,
        stopped,
        stderr: stderr_text,
        events,
    })
}

#[cfg(test)]
mod tests {
    use super::find_mcp_bin_in_dir;

    #[test]
    fn find_mcp_bin_prefers_exact_name_over_sidecar_triple() {
        let dir = tempfile::tempdir().unwrap();
        let (exact_name, triple_name) = if cfg!(windows) {
            ("archa-mcp.exe", "archa-mcp-x86_64-pc-windows-msvc.exe")
        } else {
            ("archa-mcp", "archa-mcp-x86_64-unknown-linux-gnu")
        };
        let triple = dir.path().join(triple_name);
        std::fs::write(&triple, b"bin").unwrap();
        assert_eq!(find_mcp_bin_in_dir(dir.path()), Some(triple));

        let exact = dir.path().join(exact_name);
        std::fs::write(&exact, b"bin").unwrap();
        assert_eq!(find_mcp_bin_in_dir(dir.path()), Some(exact));
    }

    #[test]
    fn find_mcp_bin_returns_none_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(find_mcp_bin_in_dir(dir.path()), None);
    }
}
