//! Window management: the general (`main`) window and one window per project folder.

use std::path::Path;

use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

/// Label of the general window in `tauri.conf.json`.
pub const MAIN: &str = "main";
/// Label prefix of project windows; `capabilities/main.json` grants `project-*` the main commands.
pub const PROJECT_PREFIX: &str = "project-";

pub fn focus_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window(MAIN) {
        focus(&win);
    }
}

fn focus<R: Runtime>(win: &tauri::WebviewWindow<R>) {
    let _ = win.unminimize();
    let _ = win.show();
    let _ = win.set_focus();
}

/// Case-insensitive, separator-insensitive form of a project folder, used as the window identity.
fn project_key(path: &str) -> String {
    let unified = path.replace('/', "\\");
    let trimmed = unified.trim_end_matches('\\');
    // `C:\` keeps its separator so the drive root differs from a bare `C:`.
    let base = if trimmed.len() == 2 && trimmed.ends_with(':') {
        unified
    } else {
        trimmed.to_owned()
    };
    base.to_lowercase()
}

/// Stable window label for a project: `project-<fnv1a64 of the normalised path>`.
pub fn project_label(path: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in project_key(path).bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{PROJECT_PREFIX}{hash:016x}")
}

/// What to do for a project open request.
#[derive(Debug, PartialEq, Eq)]
pub enum WindowPlan {
    /// A window for this project already exists: only bring it to the front.
    Focus(String),
    /// No window yet: create one with this label.
    Create(String),
}

/// Decides between focusing an existing project window and creating a new one.
pub fn plan_project_window<'a>(
    existing_labels: impl IntoIterator<Item = &'a str>,
    path: &str,
) -> WindowPlan {
    let label = project_label(path);
    if existing_labels.into_iter().any(|l| l == label) {
        WindowPlan::Focus(label)
    } else {
        WindowPlan::Create(label)
    }
}

/// Opens `path` in its own window, or focuses the one already open for it. The general window is
/// never touched. Returns the window label.
///
/// # Errors
/// Returns the Tauri error if the window cannot be created.
pub fn open_project<R: Runtime>(app: &AppHandle<R>, path: &str) -> tauri::Result<String> {
    let windows = app.webview_windows();
    match plan_project_window(windows.keys().map(String::as_str), path) {
        WindowPlan::Focus(label) => {
            if let Some(win) = windows.get(&label) {
                focus(win);
            }
            Ok(label)
        }
        WindowPlan::Create(label) => {
            // The UI reads this global as its window context (the project folder it works in).
            let context = serde_json::to_string(path).unwrap_or_else(|_| "null".to_owned());
            let title = Path::new(path)
                .file_name()
                .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned());
            let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
                .title(format!("{title} - ArchaDev"))
                .inner_size(1440.0, 900.0)
                .min_inner_size(960.0, 600.0)
                .decorations(false)
                .zoom_hotkeys_enabled(false)
                .initialization_script(format!("window.__ARCHA_PROJECT__ = {context};"))
                .build()?;
            if let Err(e) = archa_tauri_browser::disable_browser_zoom(win.as_ref()) {
                tracing::warn!(error = %e, "failed to disable native WebView2 zoom/pinch");
            }
            focus(&win);
            Ok(label)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_ignores_case_separators_and_trailing_slash() {
        let a = project_label(r"D:\Work\My Site");
        assert_eq!(a, project_label("d:/work/my site/"));
        assert_eq!(a, project_label(r"D:\WORK\MY SITE\"));
        assert!(a.starts_with(PROJECT_PREFIX));
        assert_ne!(a, project_label(r"D:\Work\Other"));
    }

    #[test]
    fn label_is_valid_for_tauri() {
        let l = project_label(r"D:\Proyek Ku\ünï");
        assert!(
            l.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        );
    }

    #[test]
    fn drive_root_differs_from_bare_drive() {
        assert_eq!(project_label(r"C:\"), project_label("c:/"));
    }

    #[test]
    fn plan_creates_then_focuses_and_never_picks_main() {
        let path = r"D:\a b\proj";
        let label = project_label(path);
        assert_eq!(
            plan_project_window([MAIN], path),
            WindowPlan::Create(label.clone())
        );
        assert_eq!(
            plan_project_window([MAIN, label.as_str()], path),
            WindowPlan::Focus(label.clone())
        );
        assert_eq!(
            plan_project_window([MAIN, label.as_str()], r"D:\other"),
            WindowPlan::Create(project_label(r"D:\other"))
        );
    }
}
