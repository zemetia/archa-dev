//! Pure timeline edit operations for AI agents and headless callers (stage C3).
//!
//! Every mutating function clones [`VideoSpec`], applies the edit, runs
//! [`crate::animate::sanitize`], checks [`crate::timeline_check::timeline_issues`], and commits
//! only when valid. Errors are plain English sentences naming the clip/track id and valid range.

mod clips;
mod cut;
mod keyframes;
mod tracks;

#[cfg(test)]
mod tests;

pub use clips::{add_clip, duplicate_clip, move_clip, remove_clip, set_clip};
pub use cut::{split_clip, trim_clip};
pub use tracks::{add_track, add_track_as, remove_track, set_track};

use crate::error::{Result, VideoError};
use crate::spec::VideoSpec;
use crate::timeline::{Clip, ClipKind, ClipLayout, TextStyle, Track};
use crate::timeline_check::timeline_issues;
use crate::validate::is_safe_id;

pub(crate) const EPS: f64 = 1e-6;
pub(crate) const DEFAULT_IMAGE_SECONDS: f64 = 3.0;
pub(crate) const DEFAULT_TEXT_SECONDS: f64 = 3.0;
pub(crate) const DEFAULT_MEDIA_SECONDS: f64 = 5.0;

/// Which edge of a clip to trim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Start,
    End,
}

/// Parameters for adding a new clip to the timeline.
#[derive(Clone, Debug)]
pub struct NewClip {
    /// Id the caller wants (letters, digits, `-`, `_`; unused). `None` = generated (`c-img-1`, ...). Lets one batch of edits
    /// refer to a clip it has just added.
    pub id: Option<String>,
    pub kind: ClipKind,
    pub name: Option<String>,
    pub track_id: Option<String>,
    pub start: Option<f64>,
    pub duration: Option<f64>,
    pub trim_in: f64,
    pub shot_id: Option<String>,
    pub asset_path: Option<String>,
    pub source_duration: Option<f64>,
    pub text: Option<TextStyle>,
    pub layout: Option<ClipLayout>,
    pub volume: Option<f64>,
}

/// Static properties that [`set_clip`] can update.
#[derive(Clone, Debug, Default)]
pub struct ClipPatch {
    pub name: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub scale: Option<f64>,
    pub rotation: Option<f64>,
    pub opacity: Option<f64>,
    pub text: Option<String>,
    pub text_size: Option<f64>,
    pub text_color: Option<String>,
    pub text_weight: Option<u32>,
    pub volume: Option<f64>,
    pub muted: Option<bool>,
}

pub(crate) fn try_edit<T>(
    spec: &mut VideoSpec,
    f: impl FnOnce(&mut VideoSpec) -> Result<T>,
) -> Result<T> {
    let mut next = spec.clone();
    let out = f(&mut next)?;
    crate::animate::sanitize(&mut next);
    let issues = timeline_issues(&next);
    if !issues.is_empty() {
        return Err(VideoError::Invalid(issues.join("; ")));
    }
    *spec = next;
    Ok(out)
}

pub(crate) fn is_source_bound(kind: ClipKind) -> bool {
    matches!(kind, ClipKind::Scene | ClipKind::Video | ClipKind::Audio)
}

pub(crate) fn kind_name(kind: ClipKind) -> &'static str {
    match kind {
        ClipKind::Scene => "scene",
        ClipKind::Video => "video",
        ClipKind::Image => "image",
        ClipKind::Text => "text",
        ClipKind::Audio => "audio",
    }
}

pub(crate) fn find_track_index(spec: &VideoSpec, track_id: &str) -> Result<usize> {
    spec.tracks
        .iter()
        .position(|t| t.id == track_id)
        .ok_or_else(|| {
            let known = if spec.tracks.is_empty() {
                "none".to_owned()
            } else {
                spec.tracks
                    .iter()
                    .map(|t| t.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            VideoError::Invalid(format!("track \"{track_id}\" not found (tracks: {known})"))
        })
}

pub(crate) fn find_clip_pos(spec: &VideoSpec, clip_id: &str) -> Result<(usize, usize)> {
    for (ti, track) in spec.tracks.iter().enumerate() {
        if let Some(ci) = track.clips.iter().position(|c| c.id == clip_id) {
            return Ok((ti, ci));
        }
    }
    Err(VideoError::Invalid(format!("clip \"{clip_id}\" not found")))
}

/// `wanted` when it is a usable id that no clip has yet, else an error naming the problem.
pub(crate) fn wanted_clip_id(spec: &VideoSpec, wanted: &str) -> Result<String> {
    if !is_safe_id(wanted) {
        return Err(VideoError::Invalid(format!(
            "id \"{wanted}\" must use letters, digits, - and _ only"
        )));
    }
    if spec
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .any(|c| c.id == wanted)
    {
        return Err(VideoError::Invalid(format!(
            "clip id \"{wanted}\" is already used"
        )));
    }
    Ok(wanted.to_owned())
}

pub(crate) fn unique_track_id(spec: &VideoSpec) -> String {
    (1..=u32::MAX)
        .map(|n| format!("t{n}"))
        .find(|id| spec.tracks.iter().all(|t| &t.id != id))
        .unwrap_or_else(|| "t1".to_owned())
}

pub(crate) fn unique_clip_id(spec: &VideoSpec, base: &str) -> String {
    let taken = |id: &str| {
        spec.tracks
            .iter()
            .flat_map(|t| &t.clips)
            .any(|c| c.id == id)
    };
    (1..=u32::MAX)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken(id))
        .unwrap_or_else(|| format!("{base}-1"))
}

pub(crate) fn is_audio_only_track(track: &Track) -> bool {
    !track.clips.is_empty() && track.clips.iter().all(|c| c.kind == ClipKind::Audio)
}

pub(crate) fn track_allows_kind(track: &Track, kind: ClipKind, ignore_clip_id: &str) -> bool {
    let others: Vec<&Clip> = track
        .clips
        .iter()
        .filter(|c| c.id != ignore_clip_id)
        .collect();
    if others.is_empty() {
        return true;
    }
    let all_audio = others.iter().all(|c| c.kind == ClipKind::Audio);
    if kind == ClipKind::Audio {
        all_audio
    } else {
        !all_audio
    }
}

pub(crate) fn source_length(spec: &VideoSpec, clip: &Clip) -> Option<f64> {
    match clip.kind {
        ClipKind::Scene => {
            let sid = clip.shot_id.as_deref()?;
            spec.shots.iter().find(|s| s.id == sid).map(|s| s.duration)
        }
        ClipKind::Video | ClipKind::Audio => clip.source_duration,
        ClipKind::Image | ClipKind::Text => None,
    }
}

pub(crate) fn track_end(track: &Track) -> f64 {
    track.clips.iter().map(Clip::end).fold(0.0, f64::max)
}

pub(crate) fn sort_clips(track: &mut Track) {
    track.clips.sort_by(|a, b| a.start.total_cmp(&b.start));
}

pub(crate) fn find_overlap<'a>(
    track: &'a Track,
    start: f64,
    duration: f64,
    ignore_clip_id: &str,
) -> Option<&'a Clip> {
    let end = start + duration;
    track
        .clips
        .iter()
        .filter(|c| c.id != ignore_clip_id)
        .find(|other| end > other.start + EPS && start < other.end() - EPS)
}

/// Earliest start `>= desired` on `track` where a clip of `duration` fits without overlapping.
pub(crate) fn next_free_start(
    track: &Track,
    desired: f64,
    duration: f64,
    ignore_clip_id: &str,
) -> f64 {
    let mut others: Vec<&Clip> = track
        .clips
        .iter()
        .filter(|c| c.id != ignore_clip_id)
        .collect();
    others.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut candidate = desired.max(0.0);
    for other in others {
        if other.end() <= candidate + EPS {
            continue;
        }
        if candidate + duration <= other.start + EPS {
            return candidate;
        }
        candidate = other.end();
    }
    candidate
}

pub(crate) fn check_no_overlap(
    track: &Track,
    clip_id: &str,
    start: f64,
    duration: f64,
    ignore_clip_id: &str,
) -> Result<()> {
    if let Some(other) = find_overlap(track, start, duration, ignore_clip_id) {
        let free = next_free_start(track, start, duration, ignore_clip_id);
        return Err(VideoError::Invalid(format!(
            "clip \"{clip_id}\" would overlap clip \"{}\" on track \"{}\" (free from {free:.2}s); choose start >= {free:.2} or another track",
            other.id, track.id
        )));
    }
    Ok(())
}
