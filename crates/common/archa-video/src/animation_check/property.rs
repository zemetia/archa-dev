//! What a property key on a clip means (layout field, text colour, shot parameter or effect parameter).

use crate::effects::{catalogue, effect_info};
use crate::spec::{ParamSpec, Shot, VideoSpec};
use crate::timeline::{Clip, ClipKind};

/// Resolved kind of a property key on a clip.
pub(crate) enum PropertySpec<'a> {
    Layout(&'a str),
    Color,
    ShotParam(&'a ParamSpec),
    EffectParam {
        min: f64,
        max: f64,
    },
    /// Sound level of an audio or video clip.
    Volume,
}

pub(crate) fn resolve_property<'a>(
    spec: &'a VideoSpec,
    clip: &'a Clip,
    prop: &'a str,
) -> Option<PropertySpec<'a>> {
    let cat = catalogue();
    if cat.layout_properties.iter().any(|p| p == prop) {
        return Some(PropertySpec::Layout(prop));
    }
    if cat.text_properties.iter().any(|p| p == prop) {
        return (clip.kind == ClipKind::Text).then_some(PropertySpec::Color);
    }
    if cat.audio_properties.iter().any(|p| p == prop) {
        return matches!(clip.kind, ClipKind::Audio | ClipKind::Video)
            .then_some(PropertySpec::Volume);
    }
    if let Some(key) = prop.strip_prefix("param.") {
        if clip.kind != ClipKind::Scene {
            return None;
        }
        let shot: &Shot = clip
            .shot_id
            .as_deref()
            .and_then(|id| spec.shots.iter().find(|s| s.id == id))?;
        let param = shot.params.iter().find(|p| p.key == key)?;
        return Some(PropertySpec::ShotParam(param));
    }
    if let Some(rest) = prop.strip_prefix("fx.") {
        let (fx_id, param_key) = rest.split_once('.')?;
        let fx = clip.effects.iter().find(|e| e.id == fx_id)?;
        let param = effect_info(fx.kind)
            .params
            .iter()
            .find(|p| p.key == param_key)?;
        return Some(PropertySpec::EffectParam {
            min: param.min,
            max: param.max,
        });
    }
    None
}
