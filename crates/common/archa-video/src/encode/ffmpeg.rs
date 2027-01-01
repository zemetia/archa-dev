//! Locate the FFmpeg binary: app plugins folder first, then `PATH`.

use std::path::{Path, PathBuf};

use crate::error::{Result, VideoError};

#[cfg(windows)]
const FFMPEG_BIN: &str = "ffmpeg.exe";
#[cfg(not(windows))]
const FFMPEG_BIN: &str = "ffmpeg";

/// Find `ffmpeg`: `<plugins_dir>/ffmpeg/bin/ffmpeg(.exe)` first, then `PATH`.
pub fn locate_ffmpeg(plugins_dir: &Path) -> Result<PathBuf> {
    let bundled = plugins_dir.join("ffmpeg").join("bin").join(FFMPEG_BIN);
    if bundled.is_file() {
        return Ok(bundled);
    }

    let path_var = std::env::var("PATH").unwrap_or_default();
    find_in_path(&path_var, Path::is_file).ok_or(VideoError::FfmpegMissing)
}

fn find_in_path(path_var: &str, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    for dir in std::env::split_paths(path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let candidate = dir.join(FFMPEG_BIN);
        if exists(&candidate) {
            return Some(candidate);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_matching_binary_in_path() {
        let first = PathBuf::from("tools/a");
        let second = PathBuf::from("tools/b");
        let joined = std::env::join_paths([&first, &second])
            .unwrap()
            .into_string()
            .unwrap();
        let expected = second.join(FFMPEG_BIN);

        let found = find_in_path(&joined, |p| p == expected);
        assert_eq!(found, Some(expected));
    }

    #[test]
    fn returns_first_match_in_path_order() {
        let first = PathBuf::from("tools/first");
        let second = PathBuf::from("tools/second");
        let joined = std::env::join_paths([&first, &second])
            .unwrap()
            .into_string()
            .unwrap();
        let first_bin = first.join(FFMPEG_BIN);
        let second_bin = second.join(FFMPEG_BIN);

        let found = find_in_path(&joined, |p| p == first_bin || p == second_bin);
        assert_eq!(found, Some(first_bin));
    }

    #[test]
    fn returns_none_when_missing_or_empty() {
        assert_eq!(find_in_path("", |_| true), None);

        let dir = PathBuf::from("tools/empty");
        let joined = std::env::join_paths([&dir]).unwrap().into_string().unwrap();
        assert_eq!(find_in_path(&joined, |_| false), None);
    }

    #[test]
    fn prefers_plugins_dir_over_path() {
        let temp = tempfile::tempdir().unwrap();
        let bin_dir = temp.path().join("ffmpeg").join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        let bundled = bin_dir.join(FFMPEG_BIN);
        std::fs::write(&bundled, b"fake").unwrap();

        assert_eq!(locate_ffmpeg(temp.path()).unwrap(), bundled);
    }
}
