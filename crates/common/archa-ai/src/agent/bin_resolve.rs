//! Finds agent CLI executables and probes their version.
//!
//! A GUI-launched process (Tauri on Windows/macOS) often inherits a thinner `PATH` than the user's
//! shell, so besides `PATH` we also look in the folders where these CLIs install themselves.
//! Windows resolution honours `PATHEXT` but only returns files `CreateProcess` can run (`.exe`,
//! `.com`, `.cmd`, `.bat`): npm's extensionless sh shim and `.ps1` shim are never picked.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Extensions `CreateProcess` can run directly (not `.ps1`, not npm's extensionless sh shim).
const RUNNABLE: [&str; 4] = [".exe", ".com", ".cmd", ".bat"];

/// Environment inputs of the resolver, injectable for tests.
#[derive(Clone, Debug, Default)]
pub struct ResolveEnv {
    pub path: Option<OsString>,
    pub pathext: Option<OsString>,
    pub home: Option<PathBuf>,
    pub local_app_data: Option<PathBuf>,
    pub app_data: Option<PathBuf>,
    pub windows: bool,
}

impl ResolveEnv {
    /// Reads the real process environment.
    #[must_use]
    pub fn from_process() -> Self {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
        Self {
            path: var("PATH"),
            pathext: var("PATHEXT"),
            home: var("USERPROFILE")
                .or_else(|| var("HOME"))
                .map(PathBuf::from),
            local_app_data: var("LOCALAPPDATA").map(PathBuf::from),
            app_data: var("APPDATA").map(PathBuf::from),
            windows: cfg!(windows),
        }
    }

    fn extensions(&self) -> Vec<String> {
        if !self.windows {
            return vec![String::new()];
        }
        let mut out: Vec<String> = Vec::new();
        if let Some(raw) = &self.pathext {
            for e in raw.to_string_lossy().split(';') {
                let e = e.trim().to_ascii_lowercase();
                if RUNNABLE.contains(&e.as_str()) && !out.contains(&e) {
                    out.push(e);
                }
            }
        }
        for e in RUNNABLE {
            if !out.iter().any(|x| x == e) {
                out.push(e.to_owned());
            }
        }
        // `.exe` first: a real binary beats a shim sitting next to it.
        out.sort_by_key(|e| usize::from(e != ".exe"));
        out
    }

    /// `PATH` entries (stable ones first), then the well-known install folders for `name`.
    fn search_dirs(&self, name: &str) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = Vec::new();
        let mut volatile: Vec<PathBuf> = Vec::new();
        if let Some(p) = &self.path {
            for d in std::env::split_paths(p) {
                if d.as_os_str().is_empty() {
                    continue;
                }
                // fnm's per-shell folders vanish when that shell closes.
                if d.to_string_lossy()
                    .to_ascii_lowercase()
                    .contains("fnm_multishells")
                {
                    volatile.push(d);
                } else {
                    dirs.push(d);
                }
            }
        }
        dirs.extend(volatile);
        if let Some(home) = &self.home {
            dirs.push(home.join(".local").join("bin"));
            dirs.push(home.join(".npm-global").join("bin"));
            dirs.push(home.join(".bun").join("bin"));
            if self.windows {
                let local = self
                    .local_app_data
                    .clone()
                    .unwrap_or_else(|| home.join("AppData").join("Local"));
                let roaming = self
                    .app_data
                    .clone()
                    .unwrap_or_else(|| home.join("AppData").join("Roaming"));
                dirs.push(local.join(name).join("bin"));
                dirs.push(roaming.join("npm"));
            }
        }
        if !self.windows {
            dirs.push(PathBuf::from("/opt/homebrew/bin"));
            dirs.push(PathBuf::from("/usr/local/bin"));
        }
        // A relative entry (e.g. `.`) would resolve against the CWD: never run a binary from there.
        dirs.retain(|d| d.is_absolute());
        dirs
    }
}

#[cfg(unix)]
fn is_runnable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_runnable(p: &Path) -> bool {
    p.is_file()
}

/// Resolves `name` against an explicit environment.
#[must_use]
pub fn resolve_bin_in(name: &str, env: &ResolveEnv) -> Option<PathBuf> {
    let exts = env.extensions();
    for dir in env.search_dirs(name) {
        for ext in &exts {
            let candidate = dir.join(format!("{name}{ext}"));
            if is_runnable(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

/// Resolves `name` against the process environment.
#[must_use]
pub fn find_bin(name: &str) -> Option<PathBuf> {
    resolve_bin_in(name, &ResolveEnv::from_process())
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            for n in chars.by_ref() {
                if n.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Last non-empty line of `--version` output, ANSI stripped, capped at 80 chars.
#[must_use]
pub fn clean_version_output(raw: &str) -> Option<String> {
    let clean = strip_ansi(raw);
    let line = clean.lines().map(str::trim).rfind(|l| !l.is_empty())?;
    Some(line.chars().take(80).collect())
}

/// Reads a pipe on a thread and sends the (capped) bytes when it hits EOF.
fn drain<R: Read + Send + 'static>(r: Option<R>) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(r) = r {
            let _ = r.take(64 * 1024).read_to_end(&mut buf);
        }
        let _ = tx.send(buf);
    });
    rx
}

/// Output of a finished [`run_capture`] call.
pub(super) struct Captured {
    pub stdout: String,
    pub stderr: String,
}

/// Runs `<bin> <args>` (no window, no shell, no stdin) and captures its (capped) output.
///
/// `what` names the call in error messages (e.g. "`--version`"). On timeout the child's whole
/// process tree is killed (a `.cmd` shim spawns `node`), and the reader threads are left to end on
/// their own once the pipes close.
pub(super) fn run_capture(
    bin: &Path,
    args: &[&str],
    what: &str,
    timeout: Duration,
) -> Result<Captured, String> {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0); // own group, so the tree can be killed without touching us
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("found at {} but could not be started: {e}", bin.display()))?;
    let out = drain(child.stdout.take());
    let err = drain(child.stderr.take());
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                super::runner::kill_process_tree(&mut child);
                let _ = child.wait();
                return Err(format!(
                    "{what} timed out after {}s",
                    timeout.as_secs().max(1)
                ));
            }
            Err(e) => return Err(format!("could not wait for {what}: {e}")),
        }
    };
    // A grandchild may keep a pipe open after the CLI exits: wait briefly, never forever.
    let grace = Duration::from_millis(500);
    let stdout = String::from_utf8_lossy(&out.recv_timeout(grace).unwrap_or_default()).into_owned();
    let stderr = String::from_utf8_lossy(&err.recv_timeout(grace).unwrap_or_default()).into_owned();
    if !status.success() {
        let detail = clean_version_output(&stderr)
            .or_else(|| clean_version_output(&stdout))
            .unwrap_or_default();
        return Err(format!("{what} exited with {status}: {detail}"));
    }
    Ok(Captured { stdout, stderr })
}

/// Runs `<bin> --version` and returns the cleaned first answer line.
///
/// # Errors
/// A human-readable reason when the CLI cannot start, times out, exits non-zero or prints nothing.
pub fn probe_version(bin: &Path, timeout: Duration) -> Result<String, String> {
    let out = run_capture(bin, &["--version"], "`--version`", timeout)?;
    clean_version_output(&out.stdout)
        .or_else(|| clean_version_output(&out.stderr))
        .ok_or_else(|| "`--version` printed nothing".to_owned())
}
