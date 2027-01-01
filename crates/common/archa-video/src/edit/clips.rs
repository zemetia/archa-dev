//! Clip lifecycle and property edit operations.

use std::collections::BTreeMap;

use crate::error::{Result, VideoError};
use crate::spec::VideoSpec;
use crate::timeline::{Clip, ClipKind, MAX_VOLUME, Track};
use crate::upgrade::MIN_CLIP_SECONDS;

use super::{
    ClipPatch, DEFAULT_IMAGE_SECONDS, DEFAULT_MEDIA_SECONDS, DEFAULT_TEXT_SECONDS, EPS, NewClip,
    check_no_overlap, find_clip_pos, find_overlap, find_track_index, is_audio_only_track,
    is_source_bound, kind_name, sort_clips, track_allows_kind, track_end, try_edit, unique_clip_id,
    unique_track_id, wanted_clip_id,
};

fn clip_id_prefix(kind: ClipKind) -> &'static str {
    match kind {
        ClipKind::Scene => "c-scene",
        ClipKind::Video => "c-vid",
        ClipKind::Image => "c-img",
        ClipKind::Text => "c-txt",
        ClipKind::Audio => "c-aud",
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(path)
}

fn default_name(spec: &VideoSpec, new: &NewClip) -> String {
    if let Some(n) = new.name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return n.to_owned();
    }
    match new.kind {
        ClipKind::Scene => new
            .shot_id
            .as_deref()
            .and_then(|id| spec.shots.iter().find(|s| s.id == id))
            .map(|s| s.title.as_str())
            .filter(|t| !t.is_empty())
            .or(new.shot_id.as_deref())
            .unwrap_or("Scene")
            .to_owned(),
        ClipKind::Video | ClipKind::Image | ClipKind::Audio => {
            new.asset_path.as_deref().map_or_else(
                || kind_name(new.kind).to_owned(),
                |p| file_name(p).to_owned(),
            )
        }
        ClipKind::Text => new
            .text
            .as_ref()
            .map(|t| t.content.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Title")
            .to_owned(),
    }
}

fn resolve_duration(spec: &VideoSpec, id: &str, new: &NewClip) -> Result<f64> {
    if !new.trim_in.is_finite() || new.trim_in < 0.0 {
        return Err(VideoError::Invalid(format!(
            "clip \"{id}\": trim_in must be finite and >= 0 (got {})",
            new.trim_in
        )));
    }
    if !is_source_bound(new.kind) && new.trim_in > EPS {
        return Err(VideoError::Invalid(format!(
            "clip \"{id}\": trim_in is only allowed on scene, video and audio clips (got {} on {})",
            new.trim_in,
            kind_name(new.kind)
        )));
    }

    let source_len = match new.kind {
        ClipKind::Scene => {
            let sid = new.shot_id.as_deref().ok_or_else(|| {
                VideoError::Invalid(format!("scene clip \"{id}\" needs `shot_id`"))
            })?;
            let shot = spec.shots.iter().find(|s| s.id == sid).ok_or_else(|| {
                let known = if spec.shots.is_empty() {
                    "none".to_owned()
                } else {
                    spec.shots
                        .iter()
                        .map(|s| s.id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                VideoError::Invalid(format!(
                    "clip \"{id}\": unknown shot \"{sid}\" (known shots: {known})"
                ))
            })?;
            Some(shot.duration)
        }
        ClipKind::Video | ClipKind::Audio => new.source_duration,
        ClipKind::Image | ClipKind::Text => None,
    };

    let dur = match new.duration {
        Some(d) => {
            if !d.is_finite() || d < MIN_CLIP_SECONDS - EPS {
                return Err(VideoError::Invalid(format!(
                    "clip \"{id}\": duration must be >= {MIN_CLIP_SECONDS}s (got {d:.2}s)"
                )));
            }
            d
        }
        None => match new.kind {
            ClipKind::Image => DEFAULT_IMAGE_SECONDS,
            ClipKind::Text => DEFAULT_TEXT_SECONDS,
            ClipKind::Scene => source_len.unwrap_or(0.0) - new.trim_in,
            ClipKind::Video | ClipKind::Audio => {
                source_len.map_or(DEFAULT_MEDIA_SECONDS, |len| len - new.trim_in)
            }
        },
    };

    if dur < MIN_CLIP_SECONDS - EPS {
        let max_dur = source_len.map_or(0.0, |len| (len - new.trim_in).max(0.0));
        return Err(VideoError::Invalid(format!(
            "clip \"{id}\": duration must be >= {MIN_CLIP_SECONDS}s (remaining source from trim_in {:.2}s is {max_dur:.2}s)",
            new.trim_in
        )));
    }
    if let Some(len) = source_len
        && new.trim_in + dur > len + EPS
    {
        let max_dur = (len - new.trim_in).max(0.0);
        return Err(VideoError::Invalid(format!(
            "clip \"{id}\": duration {dur:.2}s from trim_in {:.2}s exceeds source length {len:.2}s (choose duration <= {max_dur:.2}s)",
            new.trim_in
        )));
    }
    Ok(dur)
}

fn choose_track(
    spec: &mut VideoSpec,
    kind: ClipKind,
    desired_start: Option<f64>,
    duration: f64,
) -> usize {
    let fits = |track: &Track| match desired_start {
        Some(s) => find_overlap(track, s, duration, "").is_none(),
        None => true,
    };

    if kind == ClipKind::Audio {
        if let Some(idx) = spec
            .tracks
            .iter()
            .position(|t| is_audio_only_track(t) && fits(t))
        {
            return idx;
        }
        let id = unique_track_id(spec);
        spec.tracks.push(Track {
            id,
            name: "Audio".to_owned(),
            hidden: false,
            clips: Vec::new(),
        });
        return spec.tracks.len() - 1;
    }

    if let Some(idx) = spec
        .tracks
        .iter()
        .position(|t| t.clips.iter().any(|c| c.kind == kind) && fits(t))
    {
        return idx;
    }
    if let Some(idx) = spec
        .tracks
        .iter()
        .position(|t| !is_audio_only_track(t) && fits(t))
    {
        return idx;
    }

    let has_scene_track = spec
        .tracks
        .iter()
        .any(|t| t.clips.iter().any(|c| c.kind == ClipKind::Scene));
    let id = unique_track_id(spec);
    if kind == ClipKind::Scene && !has_scene_track {
        spec.tracks.insert(
            0,
            Track {
                id,
                name: "Scenes".to_owned(),
                hidden: false,
                clips: Vec::new(),
            },
        );
        0
    } else {
        spec.tracks.push(Track {
            id,
            name: "Overlay".to_owned(),
            hidden: false,
            clips: Vec::new(),
        });
        spec.tracks.len() - 1
    }
}

/// Adds a new clip to the timeline and returns its generated unique id.
pub fn add_clip(spec: &mut VideoSpec, new: NewClip) -> Result<String> {
    try_edit(spec, |s| {
        let id = match new.id.as_deref() {
            Some(wanted) => wanted_clip_id(s, wanted)?,
            None => unique_clip_id(s, clip_id_prefix(new.kind)),
        };
        let duration = resolve_duration(s, &id, &new)?;
        let volume = new.volume.unwrap_or(1.0);
        if new.volume.is_some() && !matches!(new.kind, ClipKind::Audio | ClipKind::Video) {
            return Err(VideoError::Invalid(format!(
                "clip \"{id}\": volume is only allowed on audio and video clips, not {}",
                kind_name(new.kind)
            )));
        }
        if !volume.is_finite() || !(0.0..=MAX_VOLUME).contains(&volume) {
            return Err(VideoError::Invalid(format!(
                "clip \"{id}\": volume must be between 0 and {MAX_VOLUME} (got {volume})"
            )));
        }
        if let Some(st) = new.start
            && (!st.is_finite() || st < 0.0)
        {
            return Err(VideoError::Invalid(format!(
                "clip \"{id}\": start must be finite and >= 0 (got {st})"
            )));
        }

        let track_idx = if let Some(tid) = new.track_id.as_deref() {
            let idx = find_track_index(s, tid)?;
            if !track_allows_kind(&s.tracks[idx], new.kind, "") {
                let rule = if new.kind == ClipKind::Audio {
                    "audio clips can only go on empty or audio-only tracks"
                } else {
                    "non-audio clips cannot be placed on an audio-only track"
                };
                return Err(VideoError::Invalid(format!(
                    "clip \"{id}\" ({}) cannot go on track \"{tid}\": {rule}",
                    kind_name(new.kind)
                )));
            }
            idx
        } else {
            choose_track(s, new.kind, new.start, duration)
        };

        let start = new.start.unwrap_or_else(|| track_end(&s.tracks[track_idx]));
        check_no_overlap(&s.tracks[track_idx], &id, start, duration, "")?;

        let clip = Clip {
            id: id.clone(),
            kind: new.kind,
            name: default_name(s, &new),
            start,
            duration,
            trim_in: if is_source_bound(new.kind) {
                new.trim_in
            } else {
                0.0
            },
            shot_id: new.shot_id,
            source_duration: new.source_duration,
            asset_path: new.asset_path,
            text: new.text,
            layout: new.layout.unwrap_or_default(),
            keyframes: BTreeMap::new(),
            effects: Vec::new(),
            volume,
            muted: false,
        };
        s.tracks[track_idx].clips.push(clip);
        sort_clips(&mut s.tracks[track_idx]);
        Ok(id)
    })
}

/// Moves a clip to an exact `start` time and optionally to another track.
/// Overlaps are rejected with a free-from hint; transitions broken by the move are dropped.
pub fn move_clip(
    spec: &mut VideoSpec,
    clip_id: &str,
    start: f64,
    track_id: Option<&str>,
) -> Result<()> {
    try_edit(spec, |s| {
        if !start.is_finite() || start < 0.0 {
            return Err(VideoError::Invalid(format!(
                "clip \"{clip_id}\": start must be finite and >= 0 (got {start})"
            )));
        }
        let (src_track, src_clip) = find_clip_pos(s, clip_id)?;
        let dst_ti = match track_id {
            Some(tid) => find_track_index(s, tid)?,
            None => src_track,
        };
        let kind = s.tracks[src_track].clips[src_clip].kind;
        let duration = s.tracks[src_track].clips[src_clip].duration;

        if !track_allows_kind(&s.tracks[dst_ti], kind, clip_id) {
            let tid = &s.tracks[dst_ti].id;
            let rule = if kind == ClipKind::Audio {
                "audio clips can only go on empty or audio-only tracks"
            } else {
                "non-audio clips cannot be placed on an audio-only track"
            };
            return Err(VideoError::Invalid(format!(
                "clip \"{clip_id}\" ({}) cannot move to track \"{tid}\": {rule}",
                kind_name(kind)
            )));
        }

        check_no_overlap(&s.tracks[dst_ti], clip_id, start, duration, clip_id)?;

        let mut clip = s.tracks[src_track].clips.remove(src_clip);
        clip.start = start;
        s.tracks[dst_ti].clips.push(clip);
        sort_clips(&mut s.tracks[dst_ti]);
        Ok(())
    })
}

/// Duplicates a clip on the same track right after it if free, else at the end of the track.
/// Keyframes and effects are copied; transitions are not. Returns the new clip id.
pub fn duplicate_clip(spec: &mut VideoSpec, clip_id: &str) -> Result<String> {
    try_edit(spec, |s| {
        let (ti, ci) = find_clip_pos(s, clip_id)?;
        let original = s.tracks[ti].clips[ci].clone();
        let new_id = unique_clip_id(s, &original.id);
        let right_after = original.end();
        let start = if find_overlap(&s.tracks[ti], right_after, original.duration, "").is_none() {
            right_after
        } else {
            track_end(&s.tracks[ti])
        };

        let mut copy = original;
        copy.id.clone_from(&new_id);
        copy.start = start;
        s.tracks[ti].clips.push(copy);
        sort_clips(&mut s.tracks[ti]);
        Ok(new_id)
    })
}

/// Removes a clip. When `ripple` is true, later clips on that track shift left by its duration.
/// Removing the last clip of a shot also removes that shot from `spec.shots`.
pub fn remove_clip(spec: &mut VideoSpec, clip_id: &str, ripple: bool) -> Result<()> {
    try_edit(spec, |s| {
        let (ti, ci) = find_clip_pos(s, clip_id)?;
        let removed = s.tracks[ti].clips.remove(ci);
        let removed_end = removed.end();
        if ripple {
            for clip in &mut s.tracks[ti].clips {
                if clip.start >= removed_end - EPS {
                    clip.start = (clip.start - removed.duration).max(0.0);
                }
            }
        }
        if removed.kind == ClipKind::Scene
            && let Some(sid) = removed.shot_id.as_deref()
        {
            let still_used = s
                .tracks
                .iter()
                .flat_map(|t| &t.clips)
                .any(|c| c.kind == ClipKind::Scene && c.shot_id.as_deref() == Some(sid));
            if !still_used {
                s.shots.retain(|shot| shot.id != sid);
            }
        }
        Ok(())
    })
}

/// Updates static properties of a clip. Text fields require a `text` clip;
/// `volume`/`muted` require an `audio` or `video` clip.
pub fn set_clip(spec: &mut VideoSpec, clip_id: &str, patch: ClipPatch) -> Result<()> {
    try_edit(spec, |s| {
        let (ti, ci) = find_clip_pos(s, clip_id)?;
        let clip = &mut s.tracks[ti].clips[ci];

        let has_text_patch = patch.text.is_some()
            || patch.text_size.is_some()
            || patch.text_color.is_some()
            || patch.text_weight.is_some();
        if has_text_patch && clip.kind != ClipKind::Text {
            return Err(VideoError::Invalid(format!(
                "clip \"{clip_id}\" is a {} clip; text properties only apply to text clips",
                kind_name(clip.kind)
            )));
        }

        let has_audio_patch = patch.volume.is_some() || patch.muted.is_some();
        if has_audio_patch && !matches!(clip.kind, ClipKind::Audio | ClipKind::Video) {
            return Err(VideoError::Invalid(format!(
                "clip \"{clip_id}\" is a {} clip; volume and muted only apply to audio and video clips",
                kind_name(clip.kind)
            )));
        }

        if let Some(name) = patch.name {
            clip.name = name;
        }
        if let Some(x) = patch.x {
            clip.layout.x = x;
        }
        if let Some(y) = patch.y {
            clip.layout.y = y;
        }
        if let Some(scale) = patch.scale {
            clip.layout.scale = scale;
        }
        if let Some(rotation) = patch.rotation {
            clip.layout.rotation = rotation;
        }
        if let Some(opacity) = patch.opacity {
            clip.layout.opacity = opacity;
        }

        if has_text_patch {
            let text = clip.text.as_mut().ok_or_else(|| {
                VideoError::Invalid(format!("text clip \"{clip_id}\" is missing `text` style"))
            })?;
            if let Some(content) = patch.text {
                text.content = content;
            }
            if let Some(size) = patch.text_size {
                text.size = size;
            }
            if let Some(color) = patch.text_color {
                text.color = color;
            }
            if let Some(weight) = patch.text_weight {
                text.weight = weight;
            }
        }

        if let Some(volume) = patch.volume {
            if !volume.is_finite() || !(0.0..=MAX_VOLUME).contains(&volume) {
                return Err(VideoError::Invalid(format!(
                    "clip \"{clip_id}\": volume must be between 0 and {MAX_VOLUME} (got {volume})"
                )));
            }
            clip.volume = volume;
        }
        if let Some(muted) = patch.muted {
            clip.muted = muted;
        }
        Ok(())
    })
}
