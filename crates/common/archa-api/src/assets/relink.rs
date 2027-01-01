//! Keeps video projects pointing at a library file after it (or a folder above it) is renamed or moved.

use archa_video::VideoSpec;

use crate::{Api, Result};

/// Where a renamed or moved library item now lives, and the video projects whose references were updated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetRelocation {
    pub path: String,
    pub videos: Vec<String>,
}

/// `path` with `old` (a file, or a folder and everything below it) swapped for `new`; `None` when unrelated.
fn relocated(path: &str, old: &str, new: &str) -> Option<String> {
    if path == old {
        return Some(new.to_owned());
    }
    let rest = path.strip_prefix(old)?.strip_prefix('/')?;
    Some(format!("{new}/{rest}"))
}

/// Rewrites every clip and shot reference below `old`; returns whether anything changed.
pub(super) fn relink_spec(spec: &mut VideoSpec, old: &str, new: &str) -> bool {
    let mut changed = false;
    for clip in spec.tracks.iter_mut().flat_map(|t| &mut t.clips) {
        if let Some(next) = clip
            .asset_path
            .as_deref()
            .and_then(|p| relocated(p, old, new))
        {
            clip.asset_path = Some(next);
            changed = true;
        }
    }
    for asset in spec.shots.iter_mut().flat_map(|s| &mut s.assets) {
        if let Some(next) = relocated(&asset.file, old, new) {
            asset.file = next;
            changed = true;
        }
    }
    changed
}

impl Api {
    /// Updates the saved video projects after `old` became `new`; returns the ids that were rewritten.
    /// A project that cannot be loaded or saved is skipped (its references stay as they were).
    pub(super) fn relink_videos(&self, old: &str, new: &str) -> Result<Vec<String>> {
        let old = old.trim_matches('/');
        let mut changed = Vec::new();
        if old.is_empty() || old == new {
            return Ok(changed);
        }
        for summary in self.video_list()? {
            let edited = self.video_edit(&summary.id, |mut project| {
                let hit = relink_spec(&mut project.spec, old, new);
                Ok((project, hit))
            });
            if matches!(edited, Ok((_, true))) {
                changed.push(summary.id);
            }
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::relocated;

    #[test]
    fn files_and_folders_are_relocated_but_look_alikes_are_not() {
        assert_eq!(
            relocated("images/a.png", "images/a.png", "images/b.png").as_deref(),
            Some("images/b.png")
        );
        assert_eq!(
            relocated("images/logos/a.png", "images/logos", "brand").as_deref(),
            Some("brand/a.png")
        );
        assert_eq!(
            relocated("images/logos2/a.png", "images/logos", "brand"),
            None
        );
        assert_eq!(relocated("other/a.png", "images/a.png", "x.png"), None);
    }
}
