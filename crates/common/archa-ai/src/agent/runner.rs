//! Real CLI subprocess runner for Claude Code, Antigravity (`agy`), and Codex.
//!
//! Security guarantees:
//! - Webview IPC accepts only [`AgentCliRequest`] (no `bin`, `env`, `extra_args`, or free `cwd`).
//! - Binaries are resolved strictly on the Rust side from the fixed allowlist (`claude`/`agy`/`codex`).
//! - `env` keys and `extra_args` are allowlisted; `cwd` is canonicalized and confined to `allowed_root`.
//! - Commands spawn directly via `std::process::Command` with separate argv elements (no shell).
//! - All three adapters (`claude`, `agy`, `codex`) receive prompts via **stdin** (never argv),
//!   avoiding Windows `.cmd` `%VAR%` expansion and argv length limits.
//! - `stdin` is written on a dedicated thread so large prompts cannot deadlock against `stdout`/`stderr`.
//! - On timeout, the entire process tree is killed (`taskkill /PID <pid> /T /F` on Windows) and
//!   stdout/stderr reader threads are joined with a bounded timeout so grandchildren cannot hang us.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::adapters::{AdapterId, find_bin, parser_for};
use super::events::AgentEvent;
use crate::{AiError, Result};

const PIPE_JOIN_TIMEOUT: Duration = Duration::from_secs(2);
const ALLOWED_ENV_KEYS: &[&str] = &[
    "ARCHA_DATA_DIR",
    "ARCHA_DOC_ID",
    "ARCHA_AGENT",
    "ARCHA_THREAD_ID",
    "NO_COLOR",
];

/// Restricted IPC request accepted from the webview/UI (`run_agent_cli`).
/// Deliberately omits `bin`, `env`, `extra_args`, and `cwd`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCliRequest {
    pub adapter: AdapterId,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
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
    let mut env = vec![("ARCHA_AGENT".to_owned(), req.adapter.bin().to_owned())];
    if let Some(dir) = data_dir {
        env.push((
            "ARCHA_DATA_DIR".to_owned(),
            dir.to_string_lossy().into_owned(),
        ));
    }
    if let Some(doc) = clean_opt(req.doc_id.as_deref()) {
        env.push((
            "ARCHA_DOC_ID".to_owned(),
            validate_identifier("doc_id", doc)?,
        ));
    }
    let cwd = match (data_dir, allowed_root) {
        (Some(d), Some(root)) if d.exists() && root.exists() => Some(validate_cwd(d, root)?),
        _ => None,
    };
    let timeout_ms = req.timeout_ms.map(|ms| ms.clamp(1_000, 600_000));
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
    })
}

/// Builds the exact argv and stdin payload for an adapter without involving any shell.
/// All three adapters receive the prompt over **stdin** (never argv).
#[allow(clippy::too_many_lines)]
pub fn build_cli_command(cfg: &CliRunConfig) -> Result<BuiltCliCommand> {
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
            Some(cfg.prompt.clone())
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
            let ndjson = json!({ "event": "user", "message": { "content": cfg.prompt } });
            Some(format!("{ndjson}\n"))
        }
        AdapterId::Codex => {
            args.extend(
                ["exec", "--json", "--full-auto", "--skip-git-repo-check"]
                    .into_iter()
                    .map(str::to_owned),
            );
            if let Some(model) = clean_opt(cfg.model.as_deref()) {
                args.push("--model".to_owned());
                args.push(validate_identifier("model", model)?);
            }
            if let Some(effort) = clean_opt(cfg.effort.as_deref()) {
                args.push("-c".to_owned());
                args.push(format!(
                    "model_reasoning_effort={}",
                    validate_identifier("effort", effort)?
                ));
            }
            if let Some(sid) = clean_opt(cfg.session_id.as_deref()) {
                args.push("resume".to_owned());
                args.push(validate_identifier("session_id", sid)?);
            }
            args.push("-".to_owned());
            Some(cfg.prompt.clone())
        }
    };

    Ok(BuiltCliCommand { bin, args, stdin })
}

/// Kills the child process and its descendants (entire process tree on Windows via `taskkill /T /F`).
fn kill_process_tree(child: &mut Child) {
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
    #[cfg(not(target_os = "windows"))]
    {
        let _ = pid;
    }
    let _ = child.kill();
}

/// Spawns the configured CLI, streams parsed [`AgentEvent`] items live via `on_event`, and enforces timeout.
pub fn spawn_and_stream<F>(cfg: &CliRunConfig, mut on_event: F) -> Result<CliRunOutcome>
where
    F: FnMut(&AgentEvent),
{
    let built = build_cli_command(cfg)?;
    spawn_built_and_stream(
        cfg.adapter,
        &built,
        cfg.cwd.as_deref(),
        &cfg.env,
        cfg.timeout_ms,
        &mut on_event,
    )
}

/// Low-level subprocess streamer used by [`spawn_and_stream`] and integration tests with fake CLIs.
///
/// - Writes `stdin` on a separate thread concurrently with draining `stdout`/`stderr`.
/// - Kills the full process tree on timeout and waits on reader threads with a bounded timeout.
#[allow(clippy::too_many_lines)]
pub fn spawn_built_and_stream(
    adapter: AdapterId,
    built: &BuiltCliCommand,
    cwd: Option<&Path>,
    env: &[(String, String)],
    timeout_ms: Option<u64>,
    on_event: &mut dyn FnMut(&AgentEvent),
) -> Result<CliRunOutcome> {
    let mut cmd = Command::new(&built.bin);
    cmd.args(&built.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn().map_err(|e| {
        AiError::Agent(format!(
            "failed to spawn {} (`{}`): {e}",
            adapter.label(),
            built.bin.display()
        ))
    })?;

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
    let deadline = timeout_ms.map(|ms| Instant::now() + Duration::from_millis(ms));

    loop {
        let wait = if let Some(d) = deadline {
            if let Some(rem) = d.checked_duration_since(Instant::now()) {
                rem.min(Duration::from_millis(200))
            } else {
                timed_out = true;
                failed = true;
                kill_process_tree(&mut child);
                let ev = AgentEvent::Error {
                    text: format!(
                        "{} CLI timed out after {} ms",
                        adapter.label(),
                        timeout_ms.unwrap_or(0)
                    ),
                };
                on_event(&ev);
                events.push(ev);
                break;
            }
        } else {
            Duration::from_millis(200)
        };

        match rx.recv_timeout(wait) {
            Ok(line) => {
                for ev in parser.line(&line) {
                    match &ev {
                        AgentEvent::Session { id } => session_id = Some(id.clone()),
                        AgentEvent::Text { text } => text.clone_into(&mut last_text),
                        AgentEvent::Final { text } => text.clone_into(&mut final_text),
                        AgentEvent::Error { .. } | AgentEvent::Turn { ok: false, .. } => {
                            failed = true;
                        }
                        _ => {}
                    }
                    on_event(&ev);
                    events.push(ev);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    drop(rx);
    let _ = stdin_handle.join();
    let status = child.wait().ok();
    let exit_code = status.and_then(|s| s.code());
    // Bounded join so a grandchild holding stdout/stderr open cannot hang us indefinitely.
    let _ = stdout_done_rx.recv_timeout(PIPE_JOIN_TIMEOUT);
    let stderr_text = stderr_rx
        .recv_timeout(PIPE_JOIN_TIMEOUT)
        .unwrap_or_default();

    if !timed_out && status.is_some_and(|s| !s.success()) {
        failed = true;
    }
    if final_text.is_empty() {
        final_text = last_text;
    }

    Ok(CliRunOutcome {
        exit_code,
        session_id,
        final_text,
        failed,
        timed_out,
        stderr: stderr_text,
        events,
    })
}
