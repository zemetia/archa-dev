//! One safe way to start an agent CLI, shared by every spawn site (version probe, `agy mcp add`,
//! the streaming run).
//!
//! On Windows, npm installs CLIs as `.cmd` shims. Since the BatBadBut fix (CVE-2024-24576) Rust's
//! `Command` refuses to pass newlines, quotes, `%`, `^`, `&` ... to a `.cmd`/`.bat` ("batch file
//! arguments are invalid"), and `cmd.exe` would re-parse them anyway. So instead of going through
//! the shim we read it, find the real target (a native `.exe`, or `node <script>`) and start that
//! directly. If a shim cannot be resolved, arguments that `cmd.exe` would misread are rejected up
//! front with a clear message instead of the opaque OS error.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::bin_resolve::find_bin;

/// Bytes `cmd.exe` treats specially (or that Rust refuses) inside a batch-file argument.
const CMD_UNSAFE: [char; 9] = ['\n', '\r', '"', '%', '^', '&', '|', '<', '>'];

/// A program plus the leading arguments needed to run it (e.g. `node` + `cli.js`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub program: PathBuf,
    pub prefix: Vec<OsString>,
}

impl Launch {
    fn direct(program: &Path) -> Self {
        Self {
            program: program.to_path_buf(),
            prefix: Vec::new(),
        }
    }

    /// `true` when this still runs through `cmd.exe` (an unresolved `.cmd`/`.bat` shim).
    #[must_use]
    pub fn is_batch(&self) -> bool {
        is_batch_file(&self.program)
    }
}

fn has_ext(p: &Path, exts: &[&str]) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn is_batch_file(p: &Path) -> bool {
    has_ext(p, &["cmd", "bat"])
}

/// Pulls every `"..."` token out of a shim line.
fn quoted_tokens(line: &str) -> Vec<&str> {
    line.split('"').skip(1).step_by(2).collect()
}

/// Expands npm's `%dp0%` / `%~dp0` (the shim's own folder, trailing `\`) in a shim path token.
fn expand_dp0(token: &str, shim_dir: &Path) -> Option<PathBuf> {
    let lower = token.to_ascii_lowercase();
    let marker = ["%dp0%", "%~dp0"]
        .into_iter()
        .find(|m| lower.starts_with(m))?;
    let rest = &token[marker.len()..];
    let rest = rest.trim_start_matches(['\\', '/']);
    Some(shim_dir.join(rest.replace('\\', std::path::MAIN_SEPARATOR_STR)))
}

/// Finds the real target of an npm-style `.cmd` shim, given its text. Pure, for tests.
///
/// Recognises `"%dp0%\path\tool.exe" %*` and `"%_prog%" "%dp0%\path\cli.js" %*` (node shims, where
/// `%_prog%` is `node` or `%dp0%\node.exe`).
#[must_use]
pub fn shim_target(text: &str, shim_dir: &Path, node: Option<&Path>) -> Option<Launch> {
    for line in text.lines() {
        if !line.contains("%*") {
            continue;
        }
        let paths: Vec<PathBuf> = quoted_tokens(line)
            .into_iter()
            .filter_map(|t| expand_dp0(t, shim_dir))
            .collect();
        match paths.as_slice() {
            [exe] if has_ext(exe, &["exe", "com"]) => return Some(Launch::direct(exe)),
            [script] if has_ext(script, &["js", "cjs", "mjs"]) => {
                return Some(Launch {
                    program: node?.to_path_buf(),
                    prefix: vec![script.clone().into_os_string()],
                });
            }
            // A bundled `node.exe` in the shim folder followed by the script.
            [interp, script]
                if has_ext(interp, &["exe"]) && has_ext(script, &["js", "cjs", "mjs"]) =>
            {
                return Some(Launch {
                    program: interp.clone(),
                    prefix: vec![script.clone().into_os_string()],
                });
            }
            _ => {}
        }
    }
    None
}

/// Resolves how to run `bin`: shims are unwrapped (Windows only); anything else runs as is.
#[must_use]
pub fn resolve_launch(bin: &Path) -> Launch {
    if !cfg!(windows) || !is_batch_file(bin) {
        return Launch::direct(bin);
    }
    let Some(dir) = bin.parent() else {
        return Launch::direct(bin);
    };
    let node = find_bin("node").filter(|n| !is_batch_file(n));
    std::fs::read_to_string(bin)
        .ok()
        .and_then(|text| shim_target(&text, dir, node.as_deref()))
        .filter(|l| l.program.is_file() && l.prefix.iter().all(|p| Path::new(p).is_file()))
        .unwrap_or_else(|| Launch::direct(bin))
}

/// Rejects arguments `cmd.exe` would misparse; only relevant while `launch` is still a batch file.
///
/// # Errors
/// Names the offending argument position and character.
pub fn check_batch_args<S: AsRef<str>>(launch: &Launch, args: &[S]) -> Result<(), String> {
    if !launch.is_batch() {
        return Ok(());
    }
    for (i, a) in args.iter().enumerate() {
        if let Some(c) = a.as_ref().chars().find(|c| CMD_UNSAFE.contains(c)) {
            return Err(format!(
                "`{}` is a Windows batch shim that cannot take argument #{} (contains {c:?}); \
                 install the CLI so a native .exe or node entry point is available",
                launch.program.display(),
                i + 1
            ));
        }
    }
    Ok(())
}

/// Builds a [`Command`] for `bin` + `args` that is safe on Windows (no console window, shim
/// unwrapped). Callers add stdio, env and cwd.
///
/// # Errors
/// When the shim cannot be unwrapped and an argument is unsafe for `cmd.exe`.
pub fn command<S: AsRef<str>>(bin: &Path, args: &[S]) -> Result<Command, String> {
    let launch = resolve_launch(bin);
    check_batch_args(&launch, args)?;
    let mut cmd = Command::new(&launch.program);
    cmd.args(&launch.prefix);
    cmd.args(args.iter().map(AsRef::as_ref));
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
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE_SHIM: &str = r#"@ECHO off
GOTO start
:find_dp0
SET dp0=%~dp0
EXIT /b
:start
SETLOCAL
CALL :find_dp0
"%dp0%\node_modules\@anthropic-ai\claude-code\bin\claude.exe"   %*
"#;
    const NODE_SHIM: &str = r#"@ECHO off
SETLOCAL
CALL :find_dp0
IF EXIST "%dp0%\node.exe" (
  SET "_prog=%dp0%\node.exe"
) ELSE (
  SET "_prog=node"
)
endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%"  "%dp0%\node_modules\pkg\cli.js" %*
"#;

    fn spaced() -> PathBuf {
        PathBuf::from(r"C:\Users\PT GAR\AppData\Roaming\npm")
    }

    #[test]
    fn native_exe_shim_resolves_through_spaced_path() {
        let l = shim_target(CLAUDE_SHIM, &spaced(), None).unwrap();
        assert_eq!(l.prefix.len(), 0);
        let s = l.program.to_string_lossy().replace('/', "\\");
        assert!(s.starts_with(r"C:\Users\PT GAR\AppData\Roaming\npm"), "{s}");
        assert!(s.ends_with(r"claude-code\bin\claude.exe"), "{s}");
    }

    #[test]
    fn node_shim_runs_script_with_node() {
        let node = PathBuf::from(r"C:\Program Files\nodejs\node.exe");
        let l = shim_target(NODE_SHIM, &spaced(), Some(&node)).unwrap();
        assert_eq!(l.program, node);
        assert_eq!(l.prefix.len(), 1);
        assert!(l.prefix[0].to_string_lossy().ends_with(r"pkg\cli.js"));
    }

    #[test]
    fn node_shim_without_node_is_unresolved() {
        assert!(shim_target(NODE_SHIM, &spaced(), None).is_none());
    }

    #[test]
    fn non_shim_text_is_unresolved() {
        assert!(shim_target("@echo hello\r\n", &spaced(), None).is_none());
    }

    #[test]
    fn batch_rejects_dangerous_arguments() {
        let batch = Launch::direct(Path::new(r"C:\x\tool.cmd"));
        for bad in [
            "a\nb",
            "say \"hi\"",
            "100%",
            "a^b",
            "a&b",
            "a|b",
            "a<b",
            "a>b",
            "x\r",
        ] {
            assert!(check_batch_args(&batch, &["ok", bad]).is_err(), "{bad:?}");
        }
        assert!(check_batch_args(&batch, &["ok", "ünï ✓ 日本 --flag=1"]).is_ok());
    }

    #[test]
    fn real_executables_accept_any_argument() {
        let exe = Launch::direct(Path::new(r"C:\x\claude.exe"));
        assert!(check_batch_args(&exe, &["a\n\"%^&|<>"]).is_ok());
    }

    #[test]
    fn non_batch_bin_is_not_rewritten() {
        let p = Path::new("/usr/bin/claude");
        assert_eq!(resolve_launch(p), Launch::direct(p));
    }
}
