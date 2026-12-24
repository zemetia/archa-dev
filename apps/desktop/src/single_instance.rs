//! Single-instance lock (Stage 8 blocker F18).
//!
//! Uses `tauri-plugin-single-instance` so a second launch focuses the running window and forwards
//! its CLI arguments (e.g. a `.archa` file or `--project <dir>`) to the first instance instead of
//! failing to bind the IPC pipe or opening the same SQLite database concurrently.
//!
//! Argument parsing mirrors Electron 1.20.0's `parseArgv` / `projectRoot` in `apps/desktop/src/main/index.ts`.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Runtime};

use crate::{events, windows};

/// Intent extracted from a second instance's command-line arguments.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum OpenIntent {
    File { path: String },
    Project { path: String },
    None,
}

/// Registers the single-instance plugin. Must be registered **first** on `tauri::Builder` so a
/// duplicate process exits before dialogs, notifications, database, or IPC initialization run.
pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_single_instance::init(|app, argv, cwd| {
        handle_second_instance(app, &argv, &cwd);
    })
}

fn handle_second_instance<R: Runtime>(app: &AppHandle<R>, argv: &[String], cwd: &str) {
    windows::focus_main(app);
    let intent = parse_argv(argv, Path::new(cwd));
    if !matches!(intent, OpenIntent::None) {
        tracing::info!(?intent, "forwarded open intent from second instance");
        events::emit_open_intent(app, &intent);
    }
}

/// Resolves relative paths against `cwd`, matching Node's `path.resolve(cwd, raw)`.
fn resolve_against(cwd: &Path, raw: &str) -> PathBuf {
    let p = Path::new(raw);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        cwd.join(p)
    }
}

/// Explorer may pass `D:\work\site\` or the `.design` folder itself; both mean `D:\work\site`.
fn project_root(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    let trimmed = raw.trim_end_matches(['/', '\\']);
    let base = if trimmed.is_empty() {
        path.to_path_buf()
    } else if trimmed.len() == 2 && trimmed.as_bytes()[1] == b':' {
        PathBuf::from(format!("{trimmed}\\"))
    } else {
        PathBuf::from(trimmed)
    };
    if base
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(".design"))
    {
        return base.parent().map_or(base.clone(), Path::to_path_buf);
    }
    base
}

/// Parses a second instance's `argv` into an [`OpenIntent`].
///
/// Mirrors Electron's `parseArgv`: flags (`--file`, `--project`) accept either `--flag=value`,
/// `--flag value`, or the first positional argument if a switch landed immediately after the flag.
pub fn parse_argv(argv: &[String], cwd: &Path) -> OpenIntent {
    let tail = argv.get(1..).unwrap_or(&[]);
    let positional: Vec<&str> = tail
        .iter()
        .map(String::as_str)
        .filter(|a| !a.starts_with('-') && *a != ".")
        .collect();

    let flag = |name: &str| -> Option<&str> {
        let eq_prefix = format!("{name}=");
        if let Some(found) = tail.iter().find(|a| a.starts_with(&eq_prefix)) {
            return Some(&found[eq_prefix.len()..]);
        }
        let idx = tail.iter().position(|a| a == name)?;
        if let Some(next) = tail.get(idx + 1).map(String::as_str)
            && !next.starts_with('-')
        {
            return Some(next);
        }
        positional.first().copied()
    };

    if let Some(file) = flag("--file")
        && !file.is_empty()
    {
        return OpenIntent::File {
            path: resolve_against(cwd, file).to_string_lossy().into_owned(),
        };
    }

    if let Some(project) = flag("--project")
        && !project.is_empty()
    {
        let resolved = resolve_against(cwd, project);
        if resolved.is_dir() {
            return OpenIntent::Project {
                path: project_root(&resolved).to_string_lossy().into_owned(),
            };
        }
    }

    if let Some(bare) = positional.first() {
        let resolved = resolve_against(cwd, bare);
        if resolved.is_dir() {
            return OpenIntent::Project {
                path: project_root(&resolved).to_string_lossy().into_owned(),
            };
        }
        if resolved.exists()
            || resolved
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("archa"))
        {
            return OpenIntent::File {
                path: resolved.to_string_lossy().into_owned(),
            };
        }
    }

    OpenIntent::None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn empty_or_flags_only_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            parse_argv(&args(&["archadev"]), dir.path()),
            OpenIntent::None
        );
        assert_eq!(
            parse_argv(&args(&["archadev", "--some-switch", "."]), dir.path()),
            OpenIntent::None
        );
    }

    #[test]
    fn parses_file_flag_forms() {
        let dir = tempfile::tempdir().unwrap();
        let expected = dir.path().join("deck.archa").to_string_lossy().into_owned();
        assert_eq!(
            parse_argv(&args(&["archadev", "--file", "deck.archa"]), dir.path()),
            OpenIntent::File {
                path: expected.clone()
            }
        );
        assert_eq!(
            parse_argv(&args(&["archadev", "--file=deck.archa"]), dir.path()),
            OpenIntent::File {
                path: expected.clone()
            }
        );
        assert_eq!(
            parse_argv(
                &args(&["archadev", "--file", "--some-switch", "deck.archa"]),
                dir.path()
            ),
            OpenIntent::File { path: expected }
        );
    }

    #[test]
    fn parses_project_flag_and_strips_design_dir() {
        let dir = tempfile::tempdir().unwrap();
        let site = dir.path().join("site");
        let design = site.join(".design");
        std::fs::create_dir_all(&design).unwrap();
        let expected = site.to_string_lossy().into_owned();

        assert_eq!(
            parse_argv(
                &args(&["archadev", "--project", &design.to_string_lossy()]),
                dir.path()
            ),
            OpenIntent::Project {
                path: expected.clone()
            }
        );
        assert_eq!(
            parse_argv(
                &args(&["archadev", &format!("--project={}", site.display())]),
                dir.path()
            ),
            OpenIntent::Project { path: expected }
        );
    }

    #[test]
    fn parses_bare_archa_file_and_directory() {
        let dir = tempfile::tempdir().unwrap();
        let archa_file = dir.path().join("sample.archa");
        std::fs::write(&archa_file, b"zip").unwrap();
        assert_eq!(
            parse_argv(&args(&["archadev", "sample.archa"]), dir.path()),
            OpenIntent::File {
                path: archa_file.to_string_lossy().into_owned()
            }
        );

        let proj = dir.path().join("myproj");
        std::fs::create_dir_all(&proj).unwrap();
        assert_eq!(
            parse_argv(&args(&["archadev", &proj.to_string_lossy()]), dir.path()),
            OpenIntent::Project {
                path: proj.to_string_lossy().into_owned()
            }
        );
    }
}
