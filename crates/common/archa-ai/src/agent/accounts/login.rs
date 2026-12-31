//! Background login session manager for Claude Code, Antigravity (`agy`), and Codex.
//!
//! Spawns the CLI hidden with piped stdin/stdout/stderr, extracts the OAuth sign-in URL and code
//! prompt, lets the user paste the authorization code (or cancel at any time to kill the process
//! tree), and for `agy` snapshots and restores the host OS keyring so adding an account inside
//! ArchaDev never overwrites the computer's own `agy` login.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::identity::{extract_login_url, friendly_login_error, needs_code_prompt, strip_ansi};
use super::keyring::{
    KNOWN_TARGETS, KeyringBackend, KeyringEntry, KeyringTargetMeta, diff_targets,
    is_agy_related_target,
};
use super::store::{ensure_private_dir, save_agy_profile, save_agy_target_meta};
use super::types::{AccountAgent, LoginState};
use crate::agent::{runner, win_spawn};

const LOGIN_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const URL_WAIT_TIMEOUT: Duration = Duration::from_secs(20);
const CODE_WAIT_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_OUTPUT_CHARS: usize = 2000;
const MAX_CAPTURE_BYTES: usize = 64 * 1024;
const CAPTURE_RETRY_DELAYS_MS: [u64; 4] = [0, 150, 350, 750];

/// Profile env var names checked for diagnostics (names only, NEVER values).
const PROFILE_ENV_KEYS: [&str; 8] = [
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "HOME",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "TMP",
    "TEMP",
];

/// Snapshot of the host OS keyring entry taken before an `agy` in-app login.
#[derive(Clone, Debug)]
pub enum HostKeyringSnapshot {
    /// Snapshot was not needed or could not be read.
    Skip,
    /// Host was not signed in before login started.
    Empty,
    /// Host had this keyring entry before login started.
    Entry(KeyringEntry),
}

#[allow(clippy::struct_excessive_bools)]
struct SessionInner {
    out: String,
    url: String,
    needs_code: bool,
    done: bool,
    cancelled: bool,
    error: Option<String>,
    diagnostic: Option<String>,
    exit_ok: bool,
    stdin: Option<ChildStdin>,
    child_pid: Option<u32>,
}

/// Live handle to one CLI login subprocess.
pub struct LoginSession {
    inner: Arc<(Mutex<SessionInner>, Condvar)>,
    child: Arc<Mutex<Option<Child>>>,
}

impl LoginSession {
    /// Spawns a login subprocess for `agent`.
    ///
    /// # Errors
    /// Returns a readable reason when the profile directory or CLI process cannot be created.
    pub fn spawn(
        agent: AccountAgent,
        bin: &Path,
        profile_dir: &Path,
        email_hint: Option<&str>,
        keyring: Arc<dyn KeyringBackend>,
        host_snapshot: HostKeyringSnapshot,
        before_targets: Vec<KeyringTargetMeta>,
    ) -> Result<Self, String> {
        ensure_private_dir(profile_dir)?;

        let mut args: Vec<String> = match agent {
            AccountAgent::Claude => {
                let mut a = vec!["auth".to_owned(), "login".to_owned()];
                if let Some(email) = email_hint.map(str::trim).filter(|s| !s.is_empty()) {
                    a.push("--email".to_owned());
                    a.push(email.to_owned());
                }
                a
            }
            AccountAgent::Agy => vec!["login".to_owned(), "--no-browser".to_owned()],
            AccountAgent::Codex => vec!["login".to_owned()],
        };
        if args.iter().any(|s| s.contains('\n') || s.contains('\r')) {
            args.retain(|s| !s.contains('\n') && !s.contains('\r'));
        }

        let mut cmd = win_spawn::command(bin, &args)?;
        cmd.env("NO_COLOR", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        match agent {
            AccountAgent::Claude => {
                cmd.env("CLAUDE_CONFIG_DIR", profile_dir);
                cmd.env("BROWSER", "echo");
            }
            AccountAgent::Codex => {
                cmd.env("CODEX_HOME", profile_dir);
            }
            AccountAgent::Agy => {}
        }

        let present_env_keys: Vec<&'static str> = PROFILE_ENV_KEYS
            .into_iter()
            .filter(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty()))
            .collect();

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Gagal menjalankan CLI {}: {e}", agent.label()))?;
        let pid = child.id();
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let inner = Arc::new((
            Mutex::new(SessionInner {
                out: String::new(),
                url: String::new(),
                needs_code: matches!(agent, AccountAgent::Claude | AccountAgent::Agy),
                done: false,
                cancelled: false,
                error: None,
                diagnostic: None,
                exit_ok: false,
                stdin,
                child_pid: Some(pid),
            }),
            Condvar::new(),
        ));
        let child_arc = Arc::new(Mutex::new(Some(child)));

        if let Some(r) = stdout {
            spawn_reader(r, Arc::clone(&inner));
        }
        if let Some(r) = stderr {
            spawn_reader(r, Arc::clone(&inner));
        }

        spawn_waiter(
            agent,
            bin.to_path_buf(),
            Arc::clone(&inner),
            Arc::clone(&child_arc),
            profile_dir.to_path_buf(),
            keyring,
            host_snapshot,
            before_targets,
            present_env_keys,
        );

        Ok(Self {
            inner,
            child: child_arc,
        })
    }

    /// Waits briefly until a sign-in URL appears or the process exits.
    #[must_use]
    pub fn wait_for_url(&self) -> LoginState {
        let deadline = Instant::now() + URL_WAIT_TIMEOUT;
        let (lock, cv) = &*self.inner;
        let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
        while state.url.is_empty() && !state.done {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            let (guard, _) = cv
                .wait_timeout(state, rem.min(Duration::from_millis(200)))
                .unwrap_or_else(PoisonError::into_inner);
            state = guard;
        }
        Self::snapshot_locked(&state)
    }

    /// Current UI-safe state of this session.
    #[must_use]
    pub fn state(&self) -> LoginState {
        let state = self.inner.0.lock().unwrap_or_else(PoisonError::into_inner);
        Self::snapshot_locked(&state)
    }

    /// Sends the pasted verification code (never logged) to CLI stdin and waits for completion.
    ///
    /// # Errors
    /// Returns a readable Indonesian message if the session is closed or writing fails.
    pub fn submit_code(&self, code: &str) -> Result<bool, String> {
        let trimmed = code.trim();
        if trimmed.is_empty() || trimmed.contains('\n') || trimmed.contains('\r') {
            return Err("Tempel kode verifikasi pada satu baris.".to_owned());
        }
        {
            let mut state = self.inner.0.lock().unwrap_or_else(PoisonError::into_inner);
            if state.done {
                return Err("Sesi login sudah berakhir. Silakan mulai ulang.".to_owned());
            }
            let Some(pipe) = state.stdin.as_mut() else {
                return Err("Input CLI login tidak tersedia. Silakan mulai ulang.".to_owned());
            };
            writeln!(pipe, "{trimmed}")
                .and_then(|()| pipe.flush())
                .map_err(|_| "Gagal mengirim kode ke CLI login. Silakan mulai ulang.".to_owned())?;
        }
        let deadline = Instant::now() + CODE_WAIT_TIMEOUT;
        let (lock, cv) = &*self.inner;
        let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
        while !state.done {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            let (guard, _) = cv
                .wait_timeout(state, rem.min(Duration::from_millis(200)))
                .unwrap_or_else(PoisonError::into_inner);
            state = guard;
        }
        Ok(state.exit_ok)
    }

    /// Marks this session cancelled and kills the CLI process tree.
    pub fn cancel(&self) {
        let (lock, cv) = &*self.inner;
        {
            let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
            state.cancelled = true;
            state.stdin = None;
            state.child_pid = None;
            cv.notify_all();
        }
        kill_child_arc(&self.child);
    }

    #[must_use]
    pub fn is_done(&self) -> bool {
        self.inner
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .done
    }

    #[must_use]
    pub fn error(&self) -> Option<String> {
        self.inner
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .error
            .clone()
    }

    #[must_use]
    pub fn diagnostic(&self) -> Option<String> {
        self.inner
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .diagnostic
            .clone()
    }

    fn snapshot_locked(s: &SessionInner) -> LoginState {
        let clean = strip_ansi(&s.out);
        let tail: String = if clean.len() > MAX_OUTPUT_CHARS {
            let start = clean.len() - MAX_OUTPUT_CHARS;
            let idx = clean
                .char_indices()
                .map(|(i, _)| i)
                .find(|&i| i >= start)
                .unwrap_or(0);
            clean[idx..].trim().to_owned()
        } else {
            clean.trim().to_owned()
        };
        LoginState {
            active: !s.done,
            url: s.url.clone(),
            output: tail,
            needs_code: s.needs_code,
            error: s.error.clone(),
            diagnostic: s.diagnostic.clone(),
        }
    }
}

fn spawn_reader<R: Read + Send + 'static>(
    mut reader: R,
    shared: Arc<(Mutex<SessionInner>, Condvar)>,
) {
    thread::spawn(move || {
        let mut buf = [0u8; 2048];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let chunk = String::from_utf8_lossy(&buf[..n]);
                    let (lock, cv) = &*shared;
                    let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
                    if state.out.len() < MAX_CAPTURE_BYTES {
                        state.out.push_str(&chunk);
                    }
                    if state.url.is_empty()
                        && let Some(url) = extract_login_url(&state.out)
                    {
                        state.url = url;
                    }
                    if !state.needs_code && needs_code_prompt(&state.out) {
                        state.needs_code = true;
                    }
                    cv.notify_all();
                }
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn spawn_waiter(
    agent: AccountAgent,
    bin: PathBuf,
    waiter_inner: Arc<(Mutex<SessionInner>, Condvar)>,
    waiter_child: Arc<Mutex<Option<Child>>>,
    profile_dir_owned: PathBuf,
    keyring: Arc<dyn KeyringBackend>,
    host_snapshot: HostKeyringSnapshot,
    before_targets: Vec<KeyringTargetMeta>,
    present_env_keys: Vec<&'static str>,
) {
    thread::spawn(move || {
        let started = Instant::now();
        let mut timed_out = false;
        let status = loop {
            let cancelled = waiter_inner
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .cancelled;
            if cancelled {
                kill_child_arc(&waiter_child);
                break None;
            }
            if started.elapsed() >= LOGIN_TIMEOUT {
                timed_out = true;
                kill_child_arc(&waiter_child);
                break None;
            }
            let wait_res = waiter_child
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_mut()
                .map(Child::try_wait);
            match wait_res {
                Some(Ok(Some(s))) => break Some(s),
                Some(Ok(None)) => thread::sleep(Duration::from_millis(100)),
                Some(Err(_)) | None => break None,
            }
        };

        let exit_ok = !timed_out && status.is_some_and(|s| s.success());
        let exit_code = status.and_then(|s| s.code());
        let (capture_err, diagnostic) = if agent == AccountAgent::Agy {
            capture_and_restore_agy(
                exit_ok,
                exit_code,
                &bin,
                &profile_dir_owned,
                &keyring,
                host_snapshot,
                &before_targets,
                &present_env_keys,
            )
        } else {
            (None, None)
        };

        let (lock, cv) = &*waiter_inner;
        let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
        state.done = true;
        state.stdin = None;
        state.exit_ok = exit_ok && capture_err.is_none();
        if !state.cancelled {
            state.diagnostic = diagnostic;
            if timed_out {
                state.error = Some(friendly_login_error("timeout"));
            } else if let Some(e) = capture_err {
                state.error = Some(e);
            } else if !exit_ok {
                let msg = if state.out.trim().is_empty() {
                    format!(
                        "Proses login berhenti dengan kode {}",
                        exit_code.unwrap_or(-1)
                    )
                } else {
                    friendly_login_error(&state.out)
                };
                state.error = Some(msg);
            }
        }
        cv.notify_all();
    });
}

#[allow(clippy::too_many_arguments)]
fn capture_and_restore_agy(
    exit_ok: bool,
    exit_code: Option<i32>,
    bin: &Path,
    profile_dir: &Path,
    keyring: &Arc<dyn KeyringBackend>,
    host_snapshot: HostKeyringSnapshot,
    before_targets: &[KeyringTargetMeta],
    present_env_keys: &[&'static str],
) -> (Option<String>, Option<String>) {
    let mut captured_target: Option<String> = None;
    let mut capture_err: Option<String> = None;
    let mut diagnostic: Option<String> = None;

    if exit_ok {
        let mut last_read_err: Option<String> = None;
        let mut last_after: Vec<KeyringTargetMeta> = Vec::new();
        let mut found: Option<KeyringEntry> = None;

        for delay in CAPTURE_RETRY_DELAYS_MS {
            if delay > 0 {
                thread::sleep(Duration::from_millis(delay));
            }
            match find_new_agy_entry(keyring, before_targets) {
                Ok((Some(entry), after)) => {
                    last_after = after;
                    found = Some(entry);
                    break;
                }
                Ok((None, after)) => {
                    last_after = after;
                }
                Err(e) => {
                    last_read_err = Some(e);
                }
            }
        }

        if let Some(entry) = found {
            if entry.blob.is_empty() {
                capture_err = Some(
                    "Login agy selesai tetapi data kredensial yang terbaca kosong.".to_owned(),
                );
            } else if let Err(e) = save_agy_profile(profile_dir, &entry.blob) {
                capture_err = Some(format!("Gagal menyimpan kredensial agy: {e}"));
            } else {
                let _ = save_agy_target_meta(profile_dir, &entry.target, &entry.user);
                captured_target = Some(entry.target);
            }
        } else {
            let status_out = probe_agy_status(bin);
            let diag = format_agy_diagnostic(
                exit_code,
                before_targets,
                &last_after,
                last_read_err.as_deref(),
                status_out.as_deref(),
                present_env_keys,
            );
            diagnostic = Some(diag);
            capture_err = Some(
                "Login agy selesai, tetapi kredensial baru tidak ditemukan di Windows Credential Manager (target yang dicek: gemini:antigravity-unified, gemini:antigravity). Klik \"Salin laporan diagnosa\" di bawah untuk membantu pelacakan."
                    .to_owned(),
            );
        }
    }

    // Restore host's original agy login so ArchaDev never overwrites it.
    match host_snapshot {
        HostKeyringSnapshot::Entry(orig) => {
            if let Some(new_target) = &captured_target
                && new_target != &orig.target
            {
                let _ = keyring.delete_target(new_target);
            }
            let _ = keyring.write_entry(&orig.target, &orig.user, &orig.blob);
        }
        HostKeyringSnapshot::Empty => {
            if let Some(new_target) = &captured_target {
                let _ = keyring.delete_target(new_target);
            } else {
                let _ = keyring.delete();
            }
        }
        HostKeyringSnapshot::Skip => {}
    }
    (capture_err, diagnostic)
}

fn find_new_agy_entry(
    keyring: &Arc<dyn KeyringBackend>,
    before_targets: &[KeyringTargetMeta],
) -> Result<(Option<KeyringEntry>, Vec<KeyringTargetMeta>), String> {
    let after = keyring.list_targets().unwrap_or_default();
    // 1. Prefer any newly created or changed agy-related target (handles future renames automatically).
    for meta in diff_targets(before_targets, &after) {
        if is_agy_related_target(&meta.target)
            && let Some(entry) = keyring.read_target(&meta.target)?
            && !entry.blob.is_empty()
        {
            return Ok((Some(entry), after));
        }
    }
    // 2. Fall back to known targets in priority order (antigravity-unified, then legacy antigravity).
    if let Some(entry) = keyring.read_entry()?
        && !entry.blob.is_empty()
    {
        return Ok((Some(entry), after));
    }
    Ok((None, after))
}

fn probe_agy_status(bin: &Path) -> Option<String> {
    let mut cmd = win_spawn::command(bin, &["login", "--status"]).ok()?;
    cmd.env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let output = cmd.output().ok()?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let cleaned = crate::agent::redact::redact(&strip_ansi(&combined));
    let trimmed = cleaned.trim();
    (!trimmed.is_empty()).then(|| trimmed.chars().take(300).collect())
}

fn format_meta_list(list: &[KeyringTargetMeta]) -> String {
    if list.is_empty() {
        return "(kosong)".to_owned();
    }
    let mut out = String::new();
    for m in list {
        let _ = writeln!(
            out,
            "  - {} (user={}, type={}, persist={}, bytes={})",
            m.target, m.user, m.cred_type, m.persist, m.blob_len
        );
    }
    out.trim_end().to_owned()
}

fn format_agy_diagnostic(
    exit_code: Option<i32>,
    before: &[KeyringTargetMeta],
    after: &[KeyringTargetMeta],
    read_err: Option<&str>,
    status_out: Option<&str>,
    present_env_keys: &[&'static str],
) -> String {
    let expected = KNOWN_TARGETS
        .iter()
        .map(|(s, a)| format!("{s}:{a}"))
        .collect::<Vec<_>>()
        .join(", ");
    let diff = diff_targets(before, after);
    let mut s = String::new();
    let _ = writeln!(s, "step: capture_agy_credential");
    let _ = writeln!(
        s,
        "exit_code: {}",
        exit_code.map_or_else(|| "none".to_owned(), |c| c.to_string())
    );
    let _ = writeln!(s, "expected_targets: {expected}");
    let _ = writeln!(s, "env_keys_present: {}", present_env_keys.join(", "));
    let _ = writeln!(
        s,
        "agy_login_status: {}",
        status_out.unwrap_or("(tidak tersedia)")
    );
    if let Some(e) = read_err {
        let _ = writeln!(s, "keyring_error: {}", crate::agent::redact::redact(e));
    }
    let _ = writeln!(s, "targets_before:\n{}", format_meta_list(before));
    let _ = writeln!(s, "targets_after:\n{}", format_meta_list(after));
    let _ = writeln!(s, "targets_diff:\n{}", format_meta_list(&diff));
    s.trim_end().to_owned()
}

fn kill_child_arc(child_arc: &Arc<Mutex<Option<Child>>>) {
    if let Some(child) = child_arc
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
    {
        runner::kill_process_tree(child);
    }
}
