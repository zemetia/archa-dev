//! Real CLI subprocess runner for Claude Code, Antigravity (`agy`), and Codex.
//!
//! Security: commands are spawned directly via `std::process::Command` with separate argv elements
//! and optional stdin piping. No shell (`cmd /c`, `sh -c`) is ever invoked, so prompts and flags
//! cannot cause command injection.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::adapters::{AdapterId, find_bin, parser_for};
use super::events::AgentEvent;
use crate::{AiError, Result};

/// Configuration for running an external agent CLI (`claude`, `agy`, or `codex`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CliRunConfig {
    pub adapter: AdapterId,
    /// Optional explicit binary path (used by tests or custom installs; otherwise discovered on `PATH`).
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

/// Builds the exact argv and stdin payload for an adapter without involving any shell.
pub fn build_cli_command(cfg: &CliRunConfig) -> Result<BuiltCliCommand> {
    let bin = match &cfg.bin {
        Some(p) => p.clone(),
        None => find_bin(cfg.adapter.bin()).ok_or_else(|| {
            AiError::Agent(format!(
                "{} CLI (`{}`) was not found on PATH",
                cfg.adapter.label(),
                cfg.adapter.bin()
            ))
        })?,
    };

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
                args.push(model.to_owned());
            }
            if let Some(sid) = clean_opt(cfg.session_id.as_deref()) {
                args.push("--resume".to_owned());
                args.push(sid.to_owned());
            }
            if let Some(effort) = clean_opt(cfg.effort.as_deref()) {
                args.push("--effort".to_owned());
                args.push(effort.to_owned());
            }
            Some(cfg.prompt.clone())
        }
        AdapterId::Agy => {
            args.extend(
                [
                    "--dangerously-skip-permissions",
                    "--disable-slash-commands",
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
                args.push(model.to_owned());
            }
            if let Some(sid) = clean_opt(cfg.session_id.as_deref()) {
                args.push("--conversation".to_owned());
                args.push(sid.to_owned());
            }
            args.push("-p".to_owned());
            args.push(cfg.prompt.clone());
            None
        }
        AdapterId::Codex => {
            args.extend(
                ["exec", "--json", "--full-auto", "--skip-git-repo-check"]
                    .into_iter()
                    .map(str::to_owned),
            );
            if let Some(model) = clean_opt(cfg.model.as_deref()) {
                args.push("--model".to_owned());
                args.push(model.to_owned());
            }
            if let Some(effort) = clean_opt(cfg.effort.as_deref()) {
                args.push("-c".to_owned());
                args.push(format!("model_reasoning_effort={effort}"));
            }
            if let Some(sid) = clean_opt(cfg.session_id.as_deref()) {
                args.push("resume".to_owned());
                args.push(sid.to_owned());
            }
            args.push("-".to_owned());
            Some(cfg.prompt.clone())
        }
    };

    args.extend(cfg.extra_args.iter().cloned());
    Ok(BuiltCliCommand { bin, args, stdin })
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
#[allow(clippy::too_many_lines)]
pub fn spawn_built_and_stream(
    adapter: AdapterId,
    built: &BuiltCliCommand,
    cwd: Option<&std::path::Path>,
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

    if let Some(mut stdin) = child.stdin.take() {
        if let Some(payload) = &built.stdin {
            let _ = stdin.write_all(payload.as_bytes());
        }
        drop(stdin);
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AiError::Agent("failed to capture CLI stdout".to_owned()))?;
    let stderr = child.stderr.take();

    let stderr_handle = thread::spawn(move || -> String {
        let Some(pipe) = stderr else {
            return String::new();
        };
        let mut out = String::new();
        for line in BufReader::new(pipe)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&line);
        }
        out
    });

    let (tx, rx) = mpsc::channel::<String>();
    let stdout_handle = thread::spawn(move || {
        for line in BufReader::new(stdout)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if tx.send(line).is_err() {
                break;
            }
        }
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
                let _ = child.kill();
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

    let status = child.wait().ok();
    let exit_code = status.and_then(|s| s.code());
    let _ = stdout_handle.join();
    let stderr_text = stderr_handle.join().unwrap_or_default();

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
