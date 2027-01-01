//! The steps of the `video_timeline` tool: one JSON object per step, applied in order to a copy of the project.
//! Every step calls a pure function of `archa_video` (`edit`, `animate`), the same logic the studio uses, so an agent and a
//! person edit the timeline in the same way. A step that fails names itself and nothing is saved.

use std::collections::BTreeMap;

use archa_assets::AssetKind;
use archa_video::animate;
use archa_video::edit::{self, ClipPatch, Edge, NewClip};
use archa_video::effects::catalogue;
use archa_video::spec::ParamValue;
use archa_video::timeline::{ClipKind, ClipLayout, TextStyle};
use archa_video::{EffectKind, TransitionKind, VideoProject, VideoSpec};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Api;

const DEFAULT_KEYFRAME_EASING: &str = "easeInOut";

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum EdgeArg {
    Start,
    End,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LayoutArg {
    x: Option<f64>,
    y: Option<f64>,
    scale: Option<f64>,
    rotation: Option<f64>,
    opacity: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TextArg {
    content: String,
    size: Option<f64>,
    color: Option<String>,
    weight: Option<u32>,
}

/// One step of a `video_timeline` call.
#[derive(Debug, Deserialize)]
#[serde(
    tag = "op",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(super) enum Op {
    AddTrack {
        id: Option<String>,
        name: Option<String>,
        index: Option<usize>,
    },
    SetTrack {
        track_id: String,
        name: Option<String>,
        hidden: Option<bool>,
    },
    RemoveTrack {
        track_id: String,
    },
    AddClip {
        id: Option<String>,
        kind: Option<ClipKind>,
        track_id: Option<String>,
        start: Option<f64>,
        duration: Option<f64>,
        trim_in: Option<f64>,
        name: Option<String>,
        shot_id: Option<String>,
        asset: Option<String>,
        text: Option<TextArg>,
        volume: Option<f64>,
        layout: Option<LayoutArg>,
    },
    SplitClip {
        clip_id: String,
        at: f64,
    },
    TrimClip {
        clip_id: String,
        edge: EdgeArg,
        to: f64,
    },
    MoveClip {
        clip_id: String,
        start: f64,
        track_id: Option<String>,
    },
    DuplicateClip {
        clip_id: String,
    },
    RemoveClip {
        clip_id: String,
        ripple: Option<bool>,
    },
    SetClip {
        clip_id: String,
        name: Option<String>,
        x: Option<f64>,
        y: Option<f64>,
        scale: Option<f64>,
        rotation: Option<f64>,
        opacity: Option<f64>,
        text: Option<String>,
        text_size: Option<f64>,
        text_color: Option<String>,
        text_weight: Option<u32>,
        volume: Option<f64>,
        muted: Option<bool>,
    },
    AddKeyframe {
        clip_id: String,
        property: String,
        t: f64,
        value: ParamValue,
        easing: Option<String>,
    },
    RemoveKeyframe {
        clip_id: String,
        property: String,
        t: f64,
    },
    MoveKeyframe {
        clip_id: String,
        property: String,
        from: f64,
        to: f64,
    },
    SetKeyframeEasing {
        clip_id: String,
        property: String,
        t: f64,
        easing: String,
    },
    AddEffect {
        clip_id: String,
        kind: EffectKind,
        variant: Option<String>,
        easing: Option<String>,
        params: Option<BTreeMap<String, f64>>,
    },
    SetEffect {
        clip_id: String,
        effect_id: String,
        variant: Option<String>,
        easing: Option<String>,
        params: Option<BTreeMap<String, f64>>,
    },
    RemoveEffect {
        clip_id: String,
        effect_id: String,
    },
    SetTransition {
        from: String,
        to: String,
        kind: TransitionKind,
        duration: Option<f64>,
        easing: Option<String>,
    },
    RemoveTransition {
        id: Option<String>,
        from: Option<String>,
        to: Option<String>,
    },
}

impl Op {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::AddTrack { .. } => "addTrack",
            Self::SetTrack { .. } => "setTrack",
            Self::RemoveTrack { .. } => "removeTrack",
            Self::AddClip { .. } => "addClip",
            Self::SplitClip { .. } => "splitClip",
            Self::TrimClip { .. } => "trimClip",
            Self::MoveClip { .. } => "moveClip",
            Self::DuplicateClip { .. } => "duplicateClip",
            Self::RemoveClip { .. } => "removeClip",
            Self::SetClip { .. } => "setClip",
            Self::AddKeyframe { .. } => "addKeyframe",
            Self::RemoveKeyframe { .. } => "removeKeyframe",
            Self::MoveKeyframe { .. } => "moveKeyframe",
            Self::SetKeyframeEasing { .. } => "setKeyframeEasing",
            Self::AddEffect { .. } => "addEffect",
            Self::SetEffect { .. } => "setEffect",
            Self::RemoveEffect { .. } => "removeEffect",
            Self::SetTransition { .. } => "setTransition",
            Self::RemoveTransition { .. } => "removeTransition",
        }
    }
}

fn text_of(arg: TextArg) -> TextStyle {
    TextStyle {
        content: arg.content,
        size: arg.size.unwrap_or(0.08),
        color: arg.color.unwrap_or_else(|| "#ffffff".to_owned()),
        weight: arg.weight.unwrap_or(700),
    }
}

fn layout_of(arg: LayoutArg) -> ClipLayout {
    let base = ClipLayout::default();
    ClipLayout {
        x: arg.x.unwrap_or(base.x),
        y: arg.y.unwrap_or(base.y),
        scale: arg.scale.unwrap_or(base.scale),
        rotation: arg.rotation.unwrap_or(base.rotation),
        opacity: arg.opacity.unwrap_or(base.opacity),
    }
}

/// Applies every step to `project`; the error names the step (1-based) and says what to change.
pub(super) fn apply_all(
    api: &Api,
    project: &mut VideoProject,
    ops: Vec<Op>,
) -> Result<Vec<Value>, String> {
    let mut results = Vec::with_capacity(ops.len());
    for (i, op) in ops.into_iter().enumerate() {
        let name = op.name();
        let done = apply(api, project, op).map_err(|e| format!("step {} ({name}): {e}", i + 1))?;
        results.push(done);
    }
    Ok(results)
}

fn apply(api: &Api, project: &mut VideoProject, op: Op) -> Result<Value, String> {
    let spec = &mut project.spec;
    match op {
        Op::AddTrack { .. } | Op::SetTrack { .. } | Op::RemoveTrack { .. } => apply_track(spec, op),
        Op::AddClip { .. } | Op::SetClip { .. } => apply_new_clip(api, spec, op),
        Op::SplitClip { .. }
        | Op::TrimClip { .. }
        | Op::MoveClip { .. }
        | Op::DuplicateClip { .. }
        | Op::RemoveClip { .. } => apply_clip(spec, op),
        Op::AddKeyframe { .. }
        | Op::RemoveKeyframe { .. }
        | Op::MoveKeyframe { .. }
        | Op::SetKeyframeEasing { .. } => apply_keyframe(spec, op),
        Op::AddEffect { .. }
        | Op::SetEffect { .. }
        | Op::RemoveEffect { .. }
        | Op::SetTransition { .. }
        | Op::RemoveTransition { .. } => apply_effect(spec, op),
    }
}

fn apply_track(spec: &mut VideoSpec, op: Op) -> Result<Value, String> {
    let err = |e: archa_video::VideoError| e.to_string();
    Ok(match op {
        Op::AddTrack { id, name, index } => {
            let id =
                edit::add_track_as(spec, id.as_deref(), name.as_deref(), index).map_err(err)?;
            json!({ "op": "addTrack", "trackId": id })
        }
        Op::SetTrack {
            track_id,
            name,
            hidden,
        } => {
            edit::set_track(spec, &track_id, name.as_deref(), hidden).map_err(err)?;
            json!({ "op": "setTrack", "trackId": track_id })
        }
        Op::RemoveTrack { track_id } => {
            edit::remove_track(spec, &track_id).map_err(err)?;
            json!({ "op": "removeTrack", "trackId": track_id })
        }
        other => {
            return Err(format!(
                "step {} was routed to the wrong group",
                other.name()
            ));
        }
    })
}

fn apply_clip(spec: &mut VideoSpec, op: Op) -> Result<Value, String> {
    let err = |e: archa_video::VideoError| e.to_string();
    Ok(match op {
        Op::SplitClip { clip_id, at } => {
            let (left, right) = edit::split_clip(spec, &clip_id, at).map_err(err)?;
            json!({ "op": "splitClip", "leftId": left, "rightId": right })
        }
        Op::TrimClip { clip_id, edge, to } => {
            let edge = match edge {
                EdgeArg::Start => Edge::Start,
                EdgeArg::End => Edge::End,
            };
            edit::trim_clip(spec, &clip_id, edge, to).map_err(err)?;
            json!({ "op": "trimClip", "clipId": clip_id })
        }
        Op::MoveClip {
            clip_id,
            start,
            track_id,
        } => {
            edit::move_clip(spec, &clip_id, start, track_id.as_deref()).map_err(err)?;
            json!({ "op": "moveClip", "clipId": clip_id })
        }
        Op::DuplicateClip { clip_id } => {
            let copy = edit::duplicate_clip(spec, &clip_id).map_err(err)?;
            json!({ "op": "duplicateClip", "clipId": copy })
        }
        Op::RemoveClip { clip_id, ripple } => {
            edit::remove_clip(spec, &clip_id, ripple.unwrap_or(false)).map_err(err)?;
            json!({ "op": "removeClip", "clipId": clip_id })
        }
        other => {
            return Err(format!(
                "step {} was routed to the wrong group",
                other.name()
            ));
        }
    })
}

fn apply_new_clip(api: &Api, spec: &mut VideoSpec, op: Op) -> Result<Value, String> {
    let err = |e: archa_video::VideoError| e.to_string();
    Ok(match op {
        Op::AddClip {
            id,
            kind,
            track_id,
            start,
            duration,
            trim_in,
            name,
            shot_id,
            asset,
            text,
            volume,
            layout,
        } => {
            let (kind, source_duration) = resolve_asset(api, kind, asset.as_deref())?;
            let kind = kind
                .or_else(|| shot_id.as_ref().map(|_| ClipKind::Scene))
                .or_else(|| text.as_ref().map(|_| ClipKind::Text))
                .ok_or("say what to add: `shotId` (scene), `asset` (image, video, audio) or `text`, or give `kind`")?;
            let new = NewClip {
                id,
                kind,
                name,
                track_id,
                start,
                duration,
                trim_in: trim_in.unwrap_or(0.0),
                shot_id,
                asset_path: asset,
                source_duration,
                text: text.map(text_of),
                layout: layout.map(layout_of),
                volume,
            };
            let id = edit::add_clip(spec, new).map_err(err)?;
            let clip = spec
                .tracks
                .iter()
                .flat_map(|t| &t.clips)
                .find(|c| c.id == id);
            json!({ "op": "addClip", "clipId": id, "start": clip.map(|c| c.start), "end": clip.map(archa_video::Clip::end) })
        }
        Op::SetClip {
            clip_id,
            name,
            x,
            y,
            scale,
            rotation,
            opacity,
            text,
            text_size,
            text_color,
            text_weight,
            volume,
            muted,
        } => {
            let patch = ClipPatch {
                name,
                x,
                y,
                scale,
                rotation,
                opacity,
                text,
                text_size,
                text_color,
                text_weight,
                volume,
                muted,
            };
            edit::set_clip(spec, &clip_id, patch).map_err(err)?;
            json!({ "op": "setClip", "clipId": clip_id })
        }
        other => {
            return Err(format!(
                "step {} was routed to the wrong group",
                other.name()
            ));
        }
    })
}

fn apply_keyframe(spec: &mut VideoSpec, op: Op) -> Result<Value, String> {
    let err = |e: archa_video::VideoError| e.to_string();
    Ok(match op {
        Op::AddKeyframe {
            clip_id,
            property,
            t,
            value,
            easing,
        } => {
            let easing = easing.unwrap_or_else(|| DEFAULT_KEYFRAME_EASING.to_owned());
            animate::add_keyframe(spec, &clip_id, &property, t, value, &easing).map_err(err)?;
            json!({ "op": "addKeyframe", "clipId": clip_id, "property": property, "t": t })
        }
        Op::RemoveKeyframe {
            clip_id,
            property,
            t,
        } => {
            animate::remove_keyframe(spec, &clip_id, &property, t).map_err(err)?;
            json!({ "op": "removeKeyframe", "clipId": clip_id, "property": property })
        }
        Op::MoveKeyframe {
            clip_id,
            property,
            from,
            to,
        } => {
            animate::move_keyframe(spec, &clip_id, &property, from, to).map_err(err)?;
            json!({ "op": "moveKeyframe", "clipId": clip_id, "property": property })
        }
        Op::SetKeyframeEasing {
            clip_id,
            property,
            t,
            easing,
        } => {
            animate::set_keyframe_easing(spec, &clip_id, &property, t, &easing).map_err(err)?;
            json!({ "op": "setKeyframeEasing", "clipId": clip_id, "property": property })
        }
        other => {
            return Err(format!(
                "step {} was routed to the wrong group",
                other.name()
            ));
        }
    })
}

fn apply_effect(spec: &mut VideoSpec, op: Op) -> Result<Value, String> {
    let err = |e: archa_video::VideoError| e.to_string();
    Ok(match op {
        Op::AddEffect {
            clip_id,
            kind,
            variant,
            easing,
            params,
        } => {
            let effect_id = animate::add_effect(spec, &clip_id, kind).map_err(err)?;
            configure_effect(spec, &clip_id, &effect_id, variant, easing, params).map_err(err)?;
            json!({ "op": "addEffect", "clipId": clip_id, "effectId": effect_id })
        }
        Op::SetEffect {
            clip_id,
            effect_id,
            variant,
            easing,
            params,
        } => {
            configure_effect(spec, &clip_id, &effect_id, variant, easing, params).map_err(err)?;
            json!({ "op": "setEffect", "clipId": clip_id, "effectId": effect_id })
        }
        Op::RemoveEffect { clip_id, effect_id } => {
            animate::remove_effect(spec, &clip_id, &effect_id).map_err(err)?;
            json!({ "op": "removeEffect", "clipId": clip_id, "effectId": effect_id })
        }
        Op::SetTransition {
            from,
            to,
            kind,
            duration,
            easing,
        } => {
            let duration = duration.unwrap_or(catalogue().transition_duration.default);
            let easing = easing.unwrap_or_else(|| DEFAULT_KEYFRAME_EASING.to_owned());
            let id =
                animate::set_transition(spec, &from, &to, kind, duration, &easing).map_err(err)?;
            json!({ "op": "setTransition", "transitionId": id })
        }
        Op::RemoveTransition { id, from, to } => {
            let id = match (id, from, to) {
                (Some(id), _, _) => id,
                (None, Some(from), Some(to)) => spec
                    .transitions
                    .iter()
                    .find(|t| t.from == from && t.to == to)
                    .map(|t| t.id.clone())
                    .ok_or_else(|| format!("no transition from \"{from}\" to \"{to}\""))?,
                _ => return Err("give the transition `id`, or both `from` and `to`".to_owned()),
            };
            animate::remove_transition(spec, &id).map_err(err)?;
            json!({ "op": "removeTransition", "transitionId": id })
        }
        other => {
            return Err(format!(
                "step {} was routed to the wrong group",
                other.name()
            ));
        }
    })
}

fn configure_effect(
    spec: &mut archa_video::VideoSpec,
    clip_id: &str,
    effect_id: &str,
    variant: Option<String>,
    easing: Option<String>,
    params: Option<BTreeMap<String, f64>>,
) -> archa_video::Result<()> {
    if let Some(variant) = variant {
        animate::set_effect_variant(spec, clip_id, effect_id, &variant)?;
    }
    if let Some(easing) = easing {
        animate::set_effect_easing(spec, clip_id, effect_id, &easing)?;
    }
    for (key, value) in params.unwrap_or_default() {
        animate::set_effect_param(spec, clip_id, effect_id, &key, value)?;
    }
    Ok(())
}

/// The clip kind an `asset` implies and the length of its source (video, audio), read from the library and FFmpeg.
fn resolve_asset(
    api: &Api,
    kind: Option<ClipKind>,
    asset: Option<&str>,
) -> Result<(Option<ClipKind>, Option<f64>), String> {
    let Some(path) = asset else {
        return Ok((kind, None));
    };
    let entry = api.asset_get(path).map_err(|_| {
        format!("asset \"{path}\" is not in the library: list it with asset_list, or add it with asset_add, asset_download or video_add_picture")
    })?;
    let implied = match entry.kind {
        AssetKind::Image | AssetKind::Svg => ClipKind::Image,
        AssetKind::Video => ClipKind::Video,
        AssetKind::Audio => ClipKind::Audio,
        other => {
            return Err(format!(
                "asset \"{path}\" is {other:?}; only images, svg, video and audio can be clips"
            ));
        }
    };
    if let Some(kind) = kind
        && kind != implied
    {
        return Err(format!(
            "asset \"{path}\" is a {implied:?} file but `kind` says {kind:?}; leave `kind` out"
        ));
    }
    let source = match implied {
        ClipKind::Video | ClipKind::Audio => {
            let probed = api
                .video_probe(path)
                .ok()
                .map(|p| p.duration)
                .filter(|d| *d > 0.0);
            Some(probed.or(entry.duration).ok_or_else(|| {
                format!("could not read the length of \"{path}\" (is FFmpeg installed?); give `duration`")
            })?)
        }
        _ => None,
    };
    Ok((Some(implied), source))
}
