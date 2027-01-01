//! Pure edit operations for keyframes, clip effects and transitions (ADR-0011, stage C2).
//!
//! Every mutating function applies its change to a working copy of [`VideoSpec`], checks
//! [`animation_issues`], and commits only when valid—so a rejected edit never leaves a partial change.

mod effects;
mod keyframes;
mod sanitize;
#[cfg(test)]
mod tests;
mod transitions;

pub use effects::{
    add_effect, remove_effect, set_effect_easing, set_effect_param, set_effect_variant,
};
pub use keyframes::{add_keyframe, move_keyframe, remove_keyframe, set_keyframe_easing};
pub use sanitize::sanitize;
pub use transitions::{remove_transition, set_transition};

use crate::animation_check::animation_issues;
use crate::error::{Result, VideoError};
use crate::spec::VideoSpec;
use crate::timeline::Clip;

/// Tolerance for matching an existing keyframe by time (seconds).
pub(crate) const MATCH_EPS: f64 = 1e-3;

/// Runs `f` on a clone of `spec`; commits only if `animation_issues` passes.
pub(crate) fn try_edit<T>(
    spec: &mut VideoSpec,
    f: impl FnOnce(&mut VideoSpec) -> Result<T>,
) -> Result<T> {
    let mut next = spec.clone();
    let out = f(&mut next)?;
    let issues = animation_issues(&next);
    if !issues.is_empty() {
        return Err(VideoError::Invalid(issues.join("; ")));
    }
    *spec = next;
    Ok(out)
}

pub(crate) fn find_clip_mut<'a>(spec: &'a mut VideoSpec, clip_id: &str) -> Result<&'a mut Clip> {
    spec.tracks
        .iter_mut()
        .flat_map(|t| &mut t.clips)
        .find(|c| c.id == clip_id)
        .ok_or_else(|| VideoError::Invalid(format!("clip \"{clip_id}\" not found")))
}
