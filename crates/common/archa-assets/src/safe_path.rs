//! Turns a relative path typed by the UI or the agent into a real path inside the library root.
//!
//! Only plain names are accepted: no `..`, no absolute paths, no drive letters or UNC prefixes, no empty
//! or hidden (dot) segments, no reserved Windows names. Symlinks are never followed out of the root.

use std::path::{Component, Path, PathBuf};

use crate::error::{AssetError, Result};

const RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Splits and checks a library-relative path (`/` or `\` separated). Returns the clean segments.
pub fn segments(rel: &str) -> Result<Vec<String>> {
    let bad = || AssetError::UnsafePath(rel.to_owned());
    let raw = rel.trim();
    // `\\server\share` and `//host/x` are network paths, not a leading slash to forgive.
    if raw.starts_with("\\\\") || raw.starts_with("//") {
        return Err(bad());
    }
    let trimmed = raw.trim_matches(['/', '\\']);
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for part in trimmed.split(['/', '\\']) {
        let stem = part.split('.').next().unwrap_or("").to_ascii_lowercase();
        if part.is_empty()
            || part.starts_with('.')
            || part.ends_with([' ', '.'])
            || part.contains([':', '*', '?', '"', '<', '>', '|', '\0'])
            || part.chars().any(char::is_control)
            || RESERVED.contains(&stem.as_str())
        {
            return Err(bad());
        }
        out.push(part.to_owned());
    }
    Ok(out)
}

/// Library-relative form with `/` separators (what the index and the UI use).
pub fn normalize(rel: &str) -> Result<String> {
    Ok(segments(rel)?.join("/"))
}

/// Joins `rel` onto `root`. The result is always below `root`; an existing symlink on the way is refused.
pub fn resolve(root: &Path, rel: &str) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    for seg in segments(rel)? {
        path.push(seg);
        if path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
        {
            return Err(AssetError::UnsafePath(rel.to_owned()));
        }
    }
    debug_assert!(
        path.components()
            .all(|c| !matches!(c, Component::ParentDir))
    );
    Ok(path)
}

/// Makes a single file name safe: keeps letters, digits, `.`, `-`, `_`; never hidden, never empty.
pub fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches(['.', '-']).to_owned();
    // con.txt is refused by segments too, so the stem before the first dot is what counts.
    let stem = cleaned.split('.').next().unwrap_or("").to_ascii_lowercase();
    if cleaned.is_empty() {
        "file".to_owned()
    } else if RESERVED.contains(&stem.as_str()) {
        format!("file-{cleaned}")
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_paths_are_accepted_and_normalised() {
        assert_eq!(
            normalize("images\\logos/a.png").unwrap(),
            "images/logos/a.png"
        );
        assert_eq!(normalize("/images/").unwrap(), "images");
        assert_eq!(normalize("").unwrap(), "");
    }

    #[test]
    fn traversal_and_absolute_paths_are_refused() {
        for bad in [
            "../x",
            "a/../../x",
            "..",
            "C:/Windows",
            "C:\\x",
            "\\\\server\\share\\x",
            "a//b",
            "a/./b",
            ".hidden/x",
            "nul",
            "con.txt",
            "a/b /c",
            "a/b./c",
            "a/b:c",
            "a/b\0c",
        ] {
            assert!(segments(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn resolve_stays_inside_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let p = resolve(dir.path(), "images/a.png").unwrap();
        assert!(p.starts_with(dir.path()));
        assert!(resolve(dir.path(), "../outside").is_err());
    }

    #[test]
    fn sanitize_keeps_names_plain() {
        assert_eq!(sanitize_name("My Photo (1).PNG"), "My-Photo--1-.PNG");
        assert_eq!(sanitize_name("..."), "file");
        assert_eq!(sanitize_name("nul"), "file-nul");
        assert_eq!(sanitize_name("con.txt"), "file-con.txt");
        assert!(segments(&sanitize_name("COM1.png")).is_ok());
    }
}
