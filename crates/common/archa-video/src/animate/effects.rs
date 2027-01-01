//! Clip effect edit operations.

use crate::animation::{ClipEffect, EffectKind};
use crate::effects::{default_params, effect_info, effect_kind_name};
use crate::error::{Result, VideoError};
use crate::spec::VideoSpec;

use super::{find_clip_mut, try_edit};

fn unique_effect_id(existing: &[ClipEffect], kind: EffectKind) -> String {
    let prefix = format!("fx-{}", effect_kind_name(kind));
    (1..=u32::MAX)
        .map(|n| format!("{prefix}-{n}"))
        .find(|id| existing.iter().all(|e| &e.id != id))
        .unwrap_or(prefix)
}

/// Appends a new effect with catalogue defaults and returns its generated id (`fx-<kind>-<n>`).
pub fn add_effect(spec: &mut VideoSpec, clip_id: &str, kind: EffectKind) -> Result<String> {
    try_edit(spec, |s| {
        let clip = find_clip_mut(s, clip_id)?;
        let id = unique_effect_id(&clip.effects, kind);
        let info = effect_info(kind);
        clip.effects.push(ClipEffect {
            id: id.clone(),
            kind,
            variant: info.variant.clone().unwrap_or_default(),
            easing: String::new(),
            params: default_params(kind),
        });
        Ok(id)
    })
}

/// Removes an effect and all keyframes targeting `fx.<effect_id>.*`.
pub fn remove_effect(spec: &mut VideoSpec, clip_id: &str, effect_id: &str) -> Result<()> {
    try_edit(spec, |s| {
        let clip = find_clip_mut(s, clip_id)?;
        let before = clip.effects.len();
        clip.effects.retain(|e| e.id != effect_id);
        if clip.effects.len() == before {
            return Err(VideoError::Invalid(format!(
                "clip \"{clip_id}\": effect \"{effect_id}\" not found"
            )));
        }
        let prefix = format!("fx.{effect_id}.");
        clip.keyframes.retain(|k, _| !k.starts_with(&prefix));
        Ok(())
    })
}

/// Sets a numeric parameter on an effect.
pub fn set_effect_param(
    spec: &mut VideoSpec,
    clip_id: &str,
    effect_id: &str,
    key: &str,
    value: f64,
) -> Result<()> {
    try_edit(spec, |s| {
        let clip = find_clip_mut(s, clip_id)?;
        let fx = clip
            .effects
            .iter_mut()
            .find(|e| e.id == effect_id)
            .ok_or_else(|| {
                VideoError::Invalid(format!(
                    "clip \"{clip_id}\": effect \"{effect_id}\" not found"
                ))
            })?;
        fx.params.insert(key.to_owned(), value);
        Ok(())
    })
}

/// Sets the variant of an effect (used by `textIn`/`textOut`).
pub fn set_effect_variant(
    spec: &mut VideoSpec,
    clip_id: &str,
    effect_id: &str,
    variant: &str,
) -> Result<()> {
    try_edit(spec, |s| {
        let clip = find_clip_mut(s, clip_id)?;
        let fx = clip
            .effects
            .iter_mut()
            .find(|e| e.id == effect_id)
            .ok_or_else(|| {
                VideoError::Invalid(format!(
                    "clip \"{clip_id}\": effect \"{effect_id}\" not found"
                ))
            })?;
        variant.clone_into(&mut fx.variant);
        Ok(())
    })
}

/// Sets the easing curve of an effect.
pub fn set_effect_easing(
    spec: &mut VideoSpec,
    clip_id: &str,
    effect_id: &str,
    easing: &str,
) -> Result<()> {
    try_edit(spec, |s| {
        let clip = find_clip_mut(s, clip_id)?;
        let fx = clip
            .effects
            .iter_mut()
            .find(|e| e.id == effect_id)
            .ok_or_else(|| {
                VideoError::Invalid(format!(
                    "clip \"{clip_id}\": effect \"{effect_id}\" not found"
                ))
            })?;
        easing.clone_into(&mut fx.easing);
        Ok(())
    })
}
