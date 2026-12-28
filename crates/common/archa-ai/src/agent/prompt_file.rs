//! Moves Claude Code's long `--system-prompt` value out of argv into a private temp file.
//!
//! The designer prompt is ~30 KB of multi-line text with quotes and `%`: too close to the Windows
//! 32 767-char command-line limit and exactly what `.cmd` shims reject. `--system-prompt-file`
//! carries the same text without touching argv.

use std::path::Path;

use super::runner::{BuiltCliCommand, TempMcpConfig, ensure_private_dir};
use crate::error::{AiError, Result};

const FLAG: &str = "--system-prompt";
const FILE_FLAG: &str = "--system-prompt-file";

/// Rewrites `--system-prompt <text>` to `--system-prompt-file <file>` in `built.args`.
///
/// Returns the file guard (delete-on-drop) the caller must keep alive until the child exits, or
/// `None` when the command has no system prompt.
///
/// # Errors
/// When the temp file cannot be written.
pub(super) fn externalize_system_prompt(
    built: &mut BuiltCliCommand,
    dir: &Path,
    run_id: &str,
) -> Result<Option<TempMcpConfig>> {
    let Some(i) = built.args.iter().position(|a| a == FLAG) else {
        return Ok(None);
    };
    let Some(text) = built.args.get(i + 1).cloned() else {
        return Ok(None);
    };
    ensure_private_dir(dir)?;
    let path = dir.join(format!("system-prompt-{run_id}.md"));
    std::fs::write(&path, text)
        .map_err(|e| AiError::Agent(format!("write system prompt file: {e}")))?;
    FILE_FLAG.clone_into(&mut built.args[i]);
    built.args[i + 1] = path.to_string_lossy().into_owned();
    Ok(Some(TempMcpConfig::from_path(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built(args: &[&str]) -> BuiltCliCommand {
        BuiltCliCommand {
            bin: "claude".into(),
            args: args.iter().map(|s| (*s).to_owned()).collect(),
            stdin: None,
        }
    }

    #[test]
    fn replaces_inline_prompt_with_file() {
        let dir = tempfile::tempdir().unwrap();
        let nasty = "line1\n\"quoted\" %PATH% ^ & | < > ünï";
        let mut b = built(&["-p", "--system-prompt", nasty, "--model", "x"]);
        let guard = externalize_system_prompt(&mut b, dir.path(), "r1")
            .unwrap()
            .unwrap();
        assert_eq!(b.args[1], "--system-prompt-file");
        assert_eq!(Path::new(&b.args[2]), guard.path());
        assert_eq!(std::fs::read_to_string(guard.path()).unwrap(), nasty);
        assert!(!b.args.iter().any(|a| a.contains('\n')));
        let p = guard.path().to_path_buf();
        drop(guard);
        assert!(!p.exists());
    }

    #[test]
    fn no_system_prompt_is_a_noop() {
        let dir = tempfile::tempdir().unwrap();
        let mut b = built(&["-p"]);
        assert!(
            externalize_system_prompt(&mut b, dir.path(), "r")
                .unwrap()
                .is_none()
        );
        assert_eq!(b.args, ["-p"]);
    }
}
