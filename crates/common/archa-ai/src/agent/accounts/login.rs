//! Background login session manager for Claude Code, Antigravity (`agy`), and Codex.
//!
//! Spawns the CLI hidden with piped stdin/stdout/stderr, extracts the OAuth sign-in URL and code
//! prompt, lets the user paste the authorization code (or cancel at any time to kill the process
//! tree), and for `agy` snapshots and restores the host OS keyring so adding an account inside
//! ArchaDev never overwrites the computer's own `agy` login.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::identity::{extract_login_url, friendly_login_error, needs_code_prompt, strip_ansi};
use super::keyring::KeyringBackend;
use super::store::{ensure_private_dir, save_agy_profile};
use super::types::{AccountAgent, LoginState};
use crate::agent::{runner, win_spawn};

const LOGIN_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const URL_WAIT_TIMEOUT: Duration = Duration::from_secs(20);
const CODE_WAIT_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_OUTPUT_CHARS: usize = 2000;
const MAX_CAPTURE_BYTES: usize = 64 * 1024;

/// Snapshot of the host OS keyring entry taken before an `agy` in-app login.
#[derive(Clone, Debug)]
pub enum HostKeyringSnapshot {
    /// Snapshot was not needed or could not be read.
    Skip,
    /// Host was not signed in before login started.
    Empty,
    /// Host had this credential blob before login started.
    Blob(Vec<u8>),
}

#[allow(clippy::struct_excessive_bools)]
struct SessionInner {
    out: String,
    url: String,
    needs_code: bool,
    done: bool,
    cancelled: bool,
    error: Option<String>,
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
        // Avoid accidental shell parsing for batch shims.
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
                // Prefer showing the URL in-app instead of unexpectedly opening a browser tab before user clicks.
                cmd.env("BROWSER", "echo");
            }
            AccountAgent::Codex => {
                cmd.env("CODEX_HOME", profile_dir);
            }
            AccountAgent::Agy => {}
        }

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
            Arc::clone(&inner),
            Arc::clone(&child_arc),
            profile_dir.to_path_buf(),
            keyring,
            host_snapshot,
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

fn spawn_waiter(
    agent: AccountAgent,
    waiter_inner: Arc<(Mutex<SessionInner>, Condvar)>,
    waiter_child: Arc<Mutex<Option<Child>>>,
    profile_dir_owned: std::path::PathBuf,
    keyring: Arc<dyn KeyringBackend>,
    host_snapshot: HostKeyringSnapshot,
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
        let capture_err = if agent == AccountAgent::Agy {
            capture_and_restore_agy(exit_ok, &profile_dir_owned, &keyring, host_snapshot)
        } else {
            None
        };

        let (lock, cv) = &*waiter_inner;
        let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
        state.done = true;
        state.stdin = None;
        state.exit_ok = exit_ok && capture_err.is_none();
        if !state.cancelled {
            if timed_out {
                state.error = Some(friendly_login_error("timeout"));
            } else if let Some(e) = capture_err {
                state.error = Some(e);
            } else if !exit_ok {
                let msg = if state.out.trim().is_empty() {
                    format!(
                        "Proses login berhenti dengan kode {}",
                        status.and_then(|s| s.code()).unwrap_or(-1)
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

fn capture_and_restore_agy(
    exit_ok: bool,
    profile_dir: &Path,
    keyring: &Arc<dyn KeyringBackend>,
    host_snapshot: HostKeyringSnapshot,
) -> Option<String> {
    let capture_err = if exit_ok {
        match keyring.read() {
            Ok(Some(blob)) if !blob.is_empty() => save_agy_profile(profile_dir, &blob)
                .err()
                .map(|e| format!("Gagal menyimpan kredensial agy: {e}")),
            Ok(_) => Some(
                "Login agy selesai tetapi kredensial tidak ditemukan di keyring sistem.".to_owned(),
            ),
            Err(e) => Some(format!("Gagal membaca kredensial agy baru: {e}")),
        }
    } else {
        None
    };
    // Always restore the host's original agy login so ArchaDev never overwrites it.
    match host_snapshot {
        HostKeyringSnapshot::Blob(blob) => {
            let _ = keyring.write(&blob);
        }
        HostKeyringSnapshot::Empty => {
            let _ = keyring.delete();
        }
        HostKeyringSnapshot::Skip => {}
    }
    capture_err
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
