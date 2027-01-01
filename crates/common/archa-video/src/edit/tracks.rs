//! Track edit operations: add, update, remove.

use crate::error::{Result, VideoError};
use crate::spec::VideoSpec;
use crate::timeline::Track;
use crate::validate::is_safe_id;

use super::{find_track_index, try_edit, unique_track_id};

/// Adds a new track and returns its unique id (`t<N>`).
///
/// `index` 0 is the bottom track; `None` appends to the top.
pub fn add_track(spec: &mut VideoSpec, name: Option<&str>, index: Option<usize>) -> Result<String> {
    add_track_as(spec, None, name, index)
}

/// Like [`add_track`], with the id the caller wants (letters, digits, `-`, `_`; not used by another track).
pub fn add_track_as(
    spec: &mut VideoSpec,
    id: Option<&str>,
    name: Option<&str>,
    index: Option<usize>,
) -> Result<String> {
    try_edit(spec, |s| {
        let id = match id {
            Some(wanted) if !is_safe_id(wanted) => {
                return Err(VideoError::Invalid(format!(
                    "track id \"{wanted}\" must use letters, digits, - and _ only"
                )));
            }
            Some(wanted) if s.tracks.iter().any(|t| t.id == wanted) => {
                return Err(VideoError::Invalid(format!(
                    "track id \"{wanted}\" is already used"
                )));
            }
            Some(wanted) => wanted.to_owned(),
            None => unique_track_id(s),
        };
        let pos = match index {
            Some(i) if i > s.tracks.len() => {
                return Err(VideoError::Invalid(format!(
                    "track index {i} is out of range (0..={})",
                    s.tracks.len()
                )));
            }
            Some(i) => i,
            None => s.tracks.len(),
        };
        let label = name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map_or_else(|| format!("Track {}", s.tracks.len() + 1), str::to_owned);
        s.tracks.insert(
            pos,
            Track {
                id: id.clone(),
                name: label,
                hidden: false,
                clips: Vec::new(),
            },
        );
        Ok(id)
    })
}

/// Updates a track's name and/or hidden flag.
pub fn set_track(
    spec: &mut VideoSpec,
    track_id: &str,
    name: Option<&str>,
    hidden: Option<bool>,
) -> Result<()> {
    try_edit(spec, |s| {
        let idx = find_track_index(s, track_id)?;
        let track = &mut s.tracks[idx];
        if let Some(n) = name {
            n.clone_into(&mut track.name);
        }
        if let Some(h) = hidden {
            track.hidden = h;
        }
        Ok(())
    })
}

/// Removes a track and its clips. Shots stay in `spec.shots` so scenes can be re-added.
/// Transitions and keyframes referencing removed clips are cleaned up by `sanitize`.
pub fn remove_track(spec: &mut VideoSpec, track_id: &str) -> Result<()> {
    try_edit(spec, |s| {
        let idx = find_track_index(s, track_id)?;
        s.tracks.remove(idx);
        Ok(())
    })
}
