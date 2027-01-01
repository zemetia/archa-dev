//! Keyframe edit operations.

use crate::animation::Keyframe;
use crate::error::{Result, VideoError};
use crate::spec::{ParamValue, VideoSpec};

use super::{MATCH_EPS, find_clip_mut, try_edit};

fn find_keyframe_index(kfs: &[Keyframe], t: f64) -> Option<usize> {
    kfs.iter().position(|k| (k.t - t).abs() <= MATCH_EPS)
}

/// Inserts a keyframe sorted by time. If one already exists within `1e-3`s, replaces its value
/// and easing while keeping the existing timestamp.
pub fn add_keyframe(
    spec: &mut VideoSpec,
    clip_id: &str,
    property: &str,
    t: f64,
    value: ParamValue,
    easing: &str,
) -> Result<()> {
    try_edit(spec, |s| {
        let clip = find_clip_mut(s, clip_id)?;
        let list = clip.keyframes.entry(property.to_owned()).or_default();
        if let Some(idx) = find_keyframe_index(list, t) {
            list[idx].value = value;
            easing.clone_into(&mut list[idx].easing);
        } else {
            list.push(Keyframe {
                t,
                value,
                easing: easing.to_owned(),
            });
            list.sort_by(|a, b| a.t.total_cmp(&b.t));
        }
        Ok(())
    })
}

/// Removes the keyframe at `t` (within `1e-3`s). Drops the property entry when it becomes empty.
pub fn remove_keyframe(spec: &mut VideoSpec, clip_id: &str, property: &str, t: f64) -> Result<()> {
    try_edit(spec, |s| {
        let clip = find_clip_mut(s, clip_id)?;
        let Some(list) = clip.keyframes.get_mut(property) else {
            return Err(VideoError::Invalid(format!(
                "clip \"{clip_id}\": no keyframes on property \"{property}\""
            )));
        };
        let Some(idx) = find_keyframe_index(list, t) else {
            return Err(VideoError::Invalid(format!(
                "clip \"{clip_id}\": no keyframe near t={t}s on \"{property}\""
            )));
        };
        list.remove(idx);
        if list.is_empty() {
            clip.keyframes.remove(property);
        }
        Ok(())
    })
}

/// Moves the keyframe at `from_t` (within `1e-3`s) to `to_t`, keeping the list sorted.
pub fn move_keyframe(
    spec: &mut VideoSpec,
    clip_id: &str,
    property: &str,
    from_t: f64,
    to_t: f64,
) -> Result<()> {
    try_edit(spec, |s| {
        let clip = find_clip_mut(s, clip_id)?;
        let Some(list) = clip.keyframes.get_mut(property) else {
            return Err(VideoError::Invalid(format!(
                "clip \"{clip_id}\": no keyframes on property \"{property}\""
            )));
        };
        let Some(idx) = find_keyframe_index(list, from_t) else {
            return Err(VideoError::Invalid(format!(
                "clip \"{clip_id}\": no keyframe near t={from_t}s on \"{property}\""
            )));
        };
        list[idx].t = to_t;
        list.sort_by(|a, b| a.t.total_cmp(&b.t));
        Ok(())
    })
}

/// Updates the easing curve of the keyframe at `t` (within `1e-3`s).
pub fn set_keyframe_easing(
    spec: &mut VideoSpec,
    clip_id: &str,
    property: &str,
    t: f64,
    easing: &str,
) -> Result<()> {
    try_edit(spec, |s| {
        let clip = find_clip_mut(s, clip_id)?;
        let Some(list) = clip.keyframes.get_mut(property) else {
            return Err(VideoError::Invalid(format!(
                "clip \"{clip_id}\": no keyframes on property \"{property}\""
            )));
        };
        let Some(idx) = find_keyframe_index(list, t) else {
            return Err(VideoError::Invalid(format!(
                "clip \"{clip_id}\": no keyframe near t={t}s on \"{property}\""
            )));
        };
        easing.clone_into(&mut list[idx].easing);
        Ok(())
    })
}
