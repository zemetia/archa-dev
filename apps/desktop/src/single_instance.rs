//! Single-instance lock (Stage 8 blocker F18).
//!
//! Uses `tauri-plugin-single-instance` so a second launch focuses the running window and forwards
//! its CLI arguments (e.g. a `.archa` file or `--project <dir>`) to the first instance instead of
//! failing to bind the IPC pipe or opening the same SQLite database concurrently.
//!
//! Argument parsing mirrors Electron 1.20.0's `parseArgv` / `projectRoot` in `apps/desktop/src/main/index.ts`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime, State};

use crate::{events, windows};

/// Intent extracted from a second instance's command-line arguments.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum OpenIntent {
    File { path: String },
    Project { path: String },
    None,
}

#[derive(Default)]
struct BufferInner {
    listener_ready: bool,
    pending: Vec<OpenIntent>,
}

/// Buffers `open-intent` events emitted before the frontend listener finishes subscribing,
/// then replays them on `take_pending_open_intents`.
#[derive(Default)]
pub struct OpenIntentBuffer {
    inner: Mutex<BufferInner>,
}

impl OpenIntentBuffer {
    /// Records an intent if the frontend is not ready yet; returns `true` when it should be
    /// emitted immediately instead.
    pub fn push_or_should_emit(&self, intent: &OpenIntent) -> bool {
        let mut inner = self.inner.lock().expect("open-intent buffer lock poisoned");
        if inner.listener_ready {
            return true;
        }
        inner.pending.push(intent.clone());
        false
    }

    /// Marks the frontend listener ready and drains any buffered intents.
    pub fn take_pending(&self) -> Vec<OpenIntent> {
        let mut inner = self.inner.lock().expect("open-intent buffer lock poisoned");
        inner.listener_ready = true;
        std::mem::take(&mut inner.pending)
    }
}

/// Returns and clears any `open-intent` events buffered before the UI listener subscribed.
#[tauri::command]
pub fn take_pending_open_intents(
    window: tauri::WebviewWindow,
    buffer: State<'_, OpenIntentBuffer>,
) -> Vec<OpenIntent> {
    // Only the general window consumes file intents; project windows must not drain them.
    if window.label() == windows::MAIN {
        buffer.take_pending()
    } else {
        Vec::new()
    }
}

/// Parses startup command-line arguments. A project opens in its own window right away; a file
/// is buffered for the general window's UI until its `open-intent` listener subscribes.
pub fn enqueue_startup_intent<R: Runtime>(app: &AppHandle<R>) {
    let argv: Vec<String> = std::env::args().collect();
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let Some(buffer) = app.try_state::<OpenIntentBuffer>() else {
        return;
    };
    if let Some(intent) = enqueue_intent_from_argv(&buffer, &argv, &cwd) {
        tracing::info!(?intent, "buffered open intent from first launch argv");
    }
    if let OpenIntent::Project { path } = parse_argv(&argv, &cwd) {
        open_project_window(app, &path);
    }
}

fn open_project_window<R: Runtime>(app: &AppHandle<R>, path: &str) {
    if let Err(e) = windows::open_project(app, path) {
        tracing::warn!(error = %e, path, "failed to open project window");
    }
}

fn enqueue_intent_from_argv(
    buffer: &OpenIntentBuffer,
    argv: &[String],
    cwd: &Path,
) -> Option<OpenIntent> {
    let intent = parse_argv(argv, cwd);
    if matches!(intent, OpenIntent::None) {
        return None;
    }
    if matches!(intent, OpenIntent::File { .. }) {
        let _ = buffer.push_or_should_emit(&intent);
    }
    Some(intent)
}

/// Registers the single-instance plugin. Must be registered **first** on `tauri::Builder` so a
/// duplicate process exits before dialogs, notifications, database, or IPC initialization run.
pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_single_instance::init(|app, argv, cwd| {
        handle_second_instance(app, &argv, &cwd);
    })
}

fn handle_second_instance<R: Runtime>(app: &AppHandle<R>, argv: &[String], cwd: &str) {
    match parse_argv(argv, Path::new(cwd)) {
        OpenIntent::Project { path } => {
            // Window creation must not run on the plugin callback thread's caller; hand it off.
            let app = app.clone();
            std::thread::spawn(move || open_project_window(&app, &path));
        }
        intent @ OpenIntent::File { .. } => {
            windows::focus_main(app);
            if let Some(buffer) = app.try_state::<OpenIntentBuffer>()
                && !buffer.push_or_should_emit(&intent)
            {
                tracing::info!(
                    ?intent,
                    "buffered open intent until frontend listener ready"
                );
                return;
            }
            tracing::info!(?intent, "forwarded open intent from second instance");
            events::emit_open_intent(app, &intent);
        }
        OpenIntent::None => windows::focus_main(app),
    }
}

/// Returns `true` when `path` has a supported ArchaDev document extension (`.archa`).
fn is_archa_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("archa"))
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

/// The project root for an existing folder `path` (`.design` and trailing separators resolved).
pub fn project_root_of(path: &str) -> Option<String> {
    let p = Path::new(path);
    p.is_dir()
        .then(|| project_root(p).to_string_lossy().into_owned())
}

/// Undoes Windows command-line quoting damage: a registry command `"%1"` for a drive root gives
/// `"C:\"`, whose `\"` is read as an escaped quote and arrives as `C:"` (or `C:\"`-suffixed).
fn clean_arg(arg: &str) -> String {
    let Some(stripped) = arg.strip_suffix('"') else {
        return arg.to_owned();
    };
    if stripped.len() == 2 && stripped.as_bytes()[1] == b':' {
        format!("{stripped}\\")
    } else {
        stripped.to_owned()
    }
}

/// Parses a second instance's `argv` into an [`OpenIntent`].
///
/// Mirrors Electron's `parseArgv`: flags (`--file`, `--project`) accept either `--flag=value`,
/// `--flag value`, or the first positional argument if a switch landed immediately after the flag.
/// Bare positional file arguments must have a `.archa` extension.
pub fn parse_argv(argv: &[String], cwd: &Path) -> OpenIntent {
    let cleaned: Vec<String> = argv
        .get(1..)
        .unwrap_or(&[])
        .iter()
        .map(|a| clean_arg(a))
        .collect();
    let tail = cleaned.as_slice();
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
        if is_archa_file(&resolved) {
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

    #[test]
    fn drive_root_quote_damage_is_repaired() {
        let cwd = Path::new(r"C:\");
        assert_eq!(clean_arg(r#"C:""#), r"C:\");
        assert_eq!(clean_arg(r#"D:\my dir""#), r"D:\my dir");
        assert_eq!(clean_arg(r"D:\plain"), r"D:\plain");
        // Never panics and never invents an intent for a non-existent path.
        assert_eq!(
            parse_argv(&args(&["archadev", "--project", r#"Z:\no\such""#]), cwd),
            OpenIntent::None
        );
    }

    #[test]
    fn project_folder_with_spaces_is_one_argument() {
        let dir = tempfile::tempdir().unwrap();
        let spaced = dir.path().join("my cool project");
        std::fs::create_dir_all(&spaced).unwrap();
        let expected = OpenIntent::Project {
            path: spaced.to_string_lossy().into_owned(),
        };
        assert_eq!(
            parse_argv(
                &args(&["archadev", "--project", &spaced.to_string_lossy()]),
                dir.path()
            ),
            expected
        );
    }

    #[test]
    fn project_intent_is_not_buffered_for_the_general_window() {
        let dir = tempfile::tempdir().unwrap();
        let buffer = OpenIntentBuffer::default();
        let queued = enqueue_intent_from_argv(
            &buffer,
            &args(&["archa-desktop", "--project", &dir.path().to_string_lossy()]),
            dir.path(),
        );
        assert!(matches!(queued, Some(OpenIntent::Project { .. })));
        assert_eq!(buffer.take_pending(), Vec::<OpenIntent>::new());
    }

    #[test]
    fn rejects_non_archa_positional_file() {
        let dir = tempfile::tempdir().unwrap();
        let txt_file = dir.path().join("notes.txt");
        std::fs::write(&txt_file, b"hello").unwrap();
        assert_eq!(
            parse_argv(&args(&["archadev", "notes.txt"]), dir.path()),
            OpenIntent::None
        );
        assert_eq!(
            parse_argv(&args(&["archadev", "missing.png"]), dir.path()),
            OpenIntent::None
        );
    }

    #[test]
    fn open_intent_buffer_replays_once_and_then_emits_directly() {
        let buffer = OpenIntentBuffer::default();
        let intent = OpenIntent::File {
            path: "a.archa".into(),
        };
        assert!(!buffer.push_or_should_emit(&intent));
        let replayed = buffer.take_pending();
        assert_eq!(replayed, vec![intent.clone()]);
        assert_eq!(buffer.take_pending(), Vec::<OpenIntent>::new());
        assert!(buffer.push_or_should_emit(&intent));
    }

    #[test]
    fn enqueue_intent_from_argv_buffers_file_on_first_launch() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("deck.archa");
        let buffer = OpenIntentBuffer::default();

        let queued = enqueue_intent_from_argv(
            &buffer,
            &args(&["archa-desktop", "--file", &file.to_string_lossy()]),
            dir.path(),
        );
        let expected = OpenIntent::File {
            path: file.to_string_lossy().into_owned(),
        };
        assert_eq!(queued, Some(expected.clone()));
        assert_eq!(buffer.take_pending(), vec![expected]);
        assert_eq!(buffer.take_pending(), Vec::<OpenIntent>::new());
    }

    #[test]
    fn enqueue_intent_from_argv_ignores_empty_or_non_matching_args() {
        let dir = tempfile::tempdir().unwrap();
        let buffer = OpenIntentBuffer::default();

        assert_eq!(
            enqueue_intent_from_argv(&buffer, &args(&["archa-desktop"]), dir.path()),
            None
        );
        assert_eq!(buffer.take_pending(), Vec::<OpenIntent>::new());
    }
}
