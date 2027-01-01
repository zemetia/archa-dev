//! Transition edit operations.

use crate::animation::{Transition, TransitionKind};
use crate::error::{Result, VideoError};
use crate::spec::VideoSpec;

use super::try_edit;

fn unique_transition_id(existing: &[Transition]) -> String {
    (1..=u32::MAX)
        .map(|n| format!("tr-{n}"))
        .find(|id| existing.iter().all(|t| &t.id != id))
        .unwrap_or_else(|| "tr-1".to_owned())
}

/// Adds or replaces the transition between `from_clip` and `to_clip`. Returns the transition id.
pub fn set_transition(
    spec: &mut VideoSpec,
    from_clip: &str,
    to_clip: &str,
    kind: TransitionKind,
    duration: f64,
    easing: &str,
) -> Result<String> {
    try_edit(spec, |s| {
        if let Some(existing) = s
            .transitions
            .iter_mut()
            .find(|t| t.from == from_clip && t.to == to_clip)
        {
            existing.kind = kind;
            existing.duration = duration;
            easing.clone_into(&mut existing.easing);
            return Ok(existing.id.clone());
        }
        let id = unique_transition_id(&s.transitions);
        s.transitions.push(Transition {
            id: id.clone(),
            from: from_clip.to_owned(),
            to: to_clip.to_owned(),
            kind,
            duration,
            easing: easing.to_owned(),
        });
        Ok(id)
    })
}

/// Removes the transition with the given `id`.
pub fn remove_transition(spec: &mut VideoSpec, id: &str) -> Result<()> {
    try_edit(spec, |s| {
        let before = s.transitions.len();
        s.transitions.retain(|t| t.id != id);
        if s.transitions.len() == before {
            return Err(VideoError::Invalid(format!(
                "transition \"{id}\" not found"
            )));
        }
        Ok(())
    })
}
