//! Executable resolution for agent CLIs, against fake directory trees (never the real machine).

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use archa_ai::agent::{ResolveEnv, clean_version_output, probe_version, resolve_bin_in};

fn touch(p: &Path) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, "x").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn win_env(root: &Path, path_dirs: &[PathBuf]) -> ResolveEnv {
    ResolveEnv {
        path: Some(std::env::join_paths(path_dirs).unwrap_or_else(|_| OsString::new())),
        pathext: Some(".COM;.EXE;.BAT;.CMD;.VBS;.PS1".into()),
        home: Some(root.join("PT GAR")),
        local_app_data: Some(root.join("PT GAR/AppData/Local")),
        app_data: Some(root.join("PT GAR/AppData/Roaming")),
        windows: true,
    }
}

#[test]
fn windows_prefers_exe_over_cmd_in_a_dir_with_spaces() {
    let t = tempfile::tempdir().unwrap();
    let bin = t.path().join("PT GAR/.local/bin");
    touch(&bin.join("claude.exe"));
    touch(&bin.join("claude.cmd"));
    let env = win_env(t.path(), std::slice::from_ref(&bin));
    assert_eq!(resolve_bin_in("claude", &env), Some(bin.join("claude.exe")));
}

#[test]
fn windows_ignores_extensionless_and_ps1_shims() {
    let t = tempfile::tempdir().unwrap();
    let npm = t.path().join("npm dir");
    touch(&npm.join("codex"));
    touch(&npm.join("codex.ps1"));
    let env = win_env(t.path(), std::slice::from_ref(&npm));
    assert_eq!(resolve_bin_in("codex", &env), None);
    touch(&npm.join("codex.cmd"));
    assert_eq!(resolve_bin_in("codex", &env), Some(npm.join("codex.cmd")));
}

#[test]
fn windows_falls_back_to_known_install_dirs_when_path_is_thin() {
    let t = tempfile::tempdir().unwrap();
    let agy = t.path().join("PT GAR/AppData/Local/agy/bin/agy.exe");
    touch(&agy);
    let npm_claude = t.path().join("PT GAR/AppData/Roaming/npm/claude.cmd");
    touch(&npm_claude);
    let env = win_env(t.path(), &[]);
    assert_eq!(resolve_bin_in("agy", &env), Some(agy));
    assert_eq!(resolve_bin_in("claude", &env), Some(npm_claude));
    assert_eq!(resolve_bin_in("codex", &env), None);
}

#[test]
fn windows_without_pathext_still_finds_standard_extensions() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("a b");
    touch(&d.join("claude.bat"));
    let mut env = win_env(t.path(), std::slice::from_ref(&d));
    env.pathext = None;
    assert_eq!(resolve_bin_in("claude", &env), Some(d.join("claude.bat")));
}

#[test]
fn path_entries_win_over_fallbacks_and_fnm_multishells_come_last() {
    let t = tempfile::tempdir().unwrap();
    let fnm = t.path().join("fnm_multishells/123");
    let stable = t.path().join("stable");
    touch(&fnm.join("claude.exe"));
    touch(&stable.join("claude.exe"));
    let env = win_env(t.path(), &[fnm, stable.clone()]);
    assert_eq!(
        resolve_bin_in("claude", &env),
        Some(stable.join("claude.exe"))
    );
}

#[cfg(unix)]
#[test]
fn unix_finds_executables_and_skips_non_executable_files() {
    use std::os::unix::fs::PermissionsExt;
    let t = tempfile::tempdir().unwrap();
    let bin = t.path().join("with space/bin");
    touch(&bin.join("claude"));
    let plain = t.path().join("plain");
    touch(&plain.join("agy"));
    fs::set_permissions(plain.join("agy"), fs::Permissions::from_mode(0o644)).unwrap();
    let home = t.path().join("home");
    touch(&home.join(".local/bin/codex"));
    let env = ResolveEnv {
        path: Some(std::env::join_paths([&plain, &bin]).unwrap()),
        pathext: None,
        home: Some(home.clone()),
        local_app_data: None,
        app_data: None,
        windows: false,
    };
    assert_eq!(resolve_bin_in("claude", &env), Some(bin.join("claude")));
    assert_eq!(resolve_bin_in("agy", &env), None);
    assert_eq!(
        resolve_bin_in("codex", &env),
        Some(home.join(".local/bin/codex"))
    );
}

#[test]
fn version_output_is_cleaned() {
    assert_eq!(
        clean_version_output("\u{1b}[1mnoise\u{1b}[0m\n2.1.5 (Claude Code)\n\n").as_deref(),
        Some("2.1.5 (Claude Code)")
    );
    assert_eq!(clean_version_output("  \n"), None);
}

#[test]
fn probe_version_runs_a_real_cmd_shim_in_a_dir_with_spaces() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("PT GAR/npm");
    fs::create_dir_all(&dir).unwrap();
    #[cfg(windows)]
    let (bin, body) = (dir.join("fake.cmd"), "@echo off\r\necho 9.9.9 (fake)\r\n");
    #[cfg(unix)]
    let (bin, body) = (dir.join("fake"), "#!/bin/sh\necho 9.9.9 '(fake)'\n");
    fs::write(&bin, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let v = probe_version(&bin, std::time::Duration::from_secs(10)).unwrap();
    assert_eq!(v, "9.9.9 (fake)");
}

#[test]
fn probe_version_reports_a_clear_error_when_the_cli_cannot_start() {
    let t = tempfile::tempdir().unwrap();
    let err = probe_version(
        &t.path().join("nope.exe"),
        std::time::Duration::from_secs(2),
    )
    .unwrap_err();
    assert!(err.contains("could not be started"), "{err}");
}

#[test]
fn relative_path_entries_are_ignored_so_the_cwd_cannot_hijack() {
    // A real dir under the CWD (the crate root while testing), referenced relatively.
    let t = tempfile::Builder::new()
        .prefix("rel-hijack-")
        .tempdir_in(".")
        .unwrap();
    touch(&t.path().join("claude.exe"));
    let rel = PathBuf::from(".").join(t.path().file_name().unwrap());
    assert!(rel.is_relative());
    let mut env = win_env(Path::new("/nonexistent-root"), &[rel, PathBuf::from(".")]);
    env.home = Some(PathBuf::from("relative-home"));
    assert_eq!(resolve_bin_in("claude", &env), None);
}

#[test]
fn resolved_paths_are_always_absolute() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("bin");
    touch(&d.join("claude.exe"));
    let env = win_env(t.path(), std::slice::from_ref(&d));
    assert!(resolve_bin_in("claude", &env).unwrap().is_absolute());
}

#[test]
fn a_directory_named_like_the_binary_is_not_a_match() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path().join("bin");
    fs::create_dir_all(d.join("claude.exe")).unwrap();
    let env = win_env(t.path(), std::slice::from_ref(&d));
    assert_eq!(resolve_bin_in("claude", &env), None);
    touch(&d.join("claude.cmd"));
    assert_eq!(resolve_bin_in("claude", &env), Some(d.join("claude.cmd")));
}

/// Writes an executable script: `.cmd` on Windows, `sh` elsewhere.
fn script(dir: &Path, name: &str, win: &str, unix: &str) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    #[cfg(windows)]
    let (p, body) = (
        dir.join(format!("{name}.cmd")),
        format!("@echo off\r\n{win}\r\n"),
    );
    #[cfg(unix)]
    let (p, body) = (dir.join(name), format!("#!/bin/sh\n{unix}\n"));
    #[cfg(windows)]
    let _ = unix;
    #[cfg(unix)]
    let _ = win;
    fs::write(&p, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    }
    p
}

#[test]
fn probe_version_times_out_without_hanging() {
    let t = tempfile::tempdir().unwrap();
    let bin = script(t.path(), "hang", "ping -n 30 127.0.0.1 >nul", "sleep 30");
    let start = std::time::Instant::now();
    let err = probe_version(&bin, std::time::Duration::from_secs(1)).unwrap_err();
    assert!(err.contains("timed out"), "{err}");
    assert!(
        start.elapsed() < std::time::Duration::from_secs(10),
        "took {:?}",
        start.elapsed()
    );
}

#[cfg(unix)]
#[test]
fn probe_timeout_kills_grandchildren() {
    let t = tempfile::tempdir().unwrap();
    let pidfile = t.path().join("pid");
    let body = format!("sleep 30 &\necho $! > '{}'\nwait", pidfile.display());
    let bin = script(t.path(), "tree", "", &body);
    let _ = probe_version(&bin, std::time::Duration::from_secs(1)).unwrap_err();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let pid = fs::read_to_string(&pidfile).unwrap().trim().to_owned();
    let alive = std::process::Command::new("kill")
        .args(["-0", &pid])
        .status()
        .unwrap()
        .success();
    assert!(!alive, "grandchild {pid} survived the timeout");
}

#[test]
fn probe_version_reports_non_zero_exit_with_stderr() {
    let t = tempfile::tempdir().unwrap();
    let bin = script(
        t.path(),
        "bad",
        "echo please log in 1>&2\r\nexit /b 3",
        "echo please log in >&2; exit 3",
    );
    let err = probe_version(&bin, std::time::Duration::from_secs(10)).unwrap_err();
    assert!(
        err.contains("exited") && err.contains("please log in"),
        "{err}"
    );
}
