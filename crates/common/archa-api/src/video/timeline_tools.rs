//! `video_timeline` (batch of timeline edits), `video_catalogue` (what effects, transitions and properties exist) and the
//! timeline digest `video_get` returns. The edits themselves are in `timeline_ops`.

use archa_tools::{ToolInfo, ToolScope};
use archa_video::effects::catalogue;
use archa_video::presets;
use archa_video::{Clip, ClipKind, VideoProject, VideoSpec};
use serde::Deserialize;
use serde_json::{Value, json};

use super::timeline_ops::{Op, apply_all};
use super::tools::bad;
use crate::{Api, Result};

pub(super) const TIMELINE: &str = "video_timeline";
pub(super) const CATALOGUE: &str = "video_catalogue";
const MAX_OPS: usize = 100;

const TIMELINE_HELP: &str = "Edit the timeline of a Video AI project: a list of steps applied in order, all or nothing (one undo step in the studio). \
Read the design-video skill and call video_get first (tracks, clips, ids). Every step is an object with `op` and its fields; times are seconds on the timeline.\n\
Tracks: addTrack {id?, name?, index?} | setTrack {trackId, name?, hidden?} | removeTrack {trackId}. Track 0 is the bottom layer; a track holds audio clips OR picture clips.\n\
Clips: addClip {id?, kind?, trackId?, start?, duration?, trimIn?, name?, shotId? (scene), asset? (library path of an image, svg, video or audio), text? {content,size?,color?,weight?}, volume?, layout? {x,y,scale,rotation,opacity}} \
(kind is implied by shotId/asset/text; without trackId a fitting track is used or created; without start the clip goes after the last one) | \
splitClip {clipId, at} | trimClip {clipId, edge: start|end, to} | moveClip {clipId, start, trackId?} | duplicateClip {clipId} | removeClip {clipId, ripple?} | \
setClip {clipId, name?, x?, y?, scale?, rotation?, opacity?, text?, textSize?, textColor?, textWeight?, volume?, muted?}.\n\
Animation: addKeyframe {clipId, property, t (seconds from clip start), value (number or #rrggbb), easing?} | removeKeyframe {clipId, property, t} | moveKeyframe {clipId, property, from, to} | setKeyframeEasing {clipId, property, t, easing}. \
Properties: x y scale rotation opacity (layout), color (text), volume (audio/video), param.<key> (scene slider), fx.<effectId>.<param>.\n\
Effects: addEffect {clipId, kind, variant?, easing?, params?} | setEffect {clipId, effectId, variant?, easing?, params?} | removeEffect {clipId, effectId}. Transitions between two touching clips of one track: \
setTransition {from, to, kind, duration?, easing?} | removeTransition {id | from+to}. Call video_catalogue for every effect, parameter range, transition and easing.\n\
Give your own `id` to addClip/addTrack to refer to it in later steps of the same call. Mistakes come back as a sentence naming the step; nothing is changed then.";

pub(super) fn is_timeline_tool(name: &str) -> bool {
    matches!(name, TIMELINE | CATALOGUE)
}

pub(super) fn list() -> Vec<ToolInfo> {
    vec![
        ToolInfo {
            name: TIMELINE,
            description: TIMELINE_HELP,
            input_schema: json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Video id; default the video open in the studio" },
                    "ops": {
                        "type": "array",
                        "maxItems": MAX_OPS,
                        "description": "Steps, in order. Each has `op` (addTrack, setTrack, removeTrack, addClip, splitClip, trimClip, moveClip, duplicateClip, removeClip, setClip, addKeyframe, removeKeyframe, moveKeyframe, setKeyframeEasing, addEffect, setEffect, removeEffect, setTransition, removeTransition) plus that step's fields.",
                        "items": { "type": "object", "properties": { "op": { "type": "string" } }, "required": ["op"] }
                    }
                },
                "required": ["ops"]
            }),
            scope: ToolScope::Global,
        },
        ToolInfo {
            name: CATALOGUE,
            description: "What the timeline offers: clip kinds, effects with parameter ranges and defaults, text variants, transitions, easings and keyframe property keys.",
            input_schema: json!({ "type": "object", "properties": {} }),
            scope: ToolScope::Global,
        },
    ]
}

#[derive(Deserialize)]
struct TimelineInput {
    ops: Vec<Value>,
}

impl Api {
    pub(super) fn call_timeline_tool(&self, name: &str, input: &Value) -> Result<Value> {
        match name {
            CATALOGUE => Ok(catalogue_json()),
            _ => self.tool_video_timeline(input),
        }
    }

    fn tool_video_timeline(&self, input: &Value) -> Result<Value> {
        let id = self.video_target(input)?;
        let parsed: TimelineInput = serde_json::from_value(input.clone())
            .map_err(|e| bad(TIMELINE, &format!("`ops` must be an array of steps: {e}")))?;
        if parsed.ops.is_empty() || parsed.ops.len() > MAX_OPS {
            return Err(bad(
                TIMELINE,
                &format!("give 1 to {MAX_OPS} steps in `ops`"),
            ));
        }
        let mut ops = Vec::with_capacity(parsed.ops.len());
        for (i, raw) in parsed.ops.into_iter().enumerate() {
            let label = raw
                .get("op")
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_owned();
            ops.push(
                serde_json::from_value::<Op>(raw)
                    .map_err(|e| bad(TIMELINE, &format!("step {} ({label}): {e}", i + 1)))?,
            );
        }
        let (project, results) = self.video_edit(&id, |mut project| {
            let results = apply_all(self, &mut project, ops).map_err(|e| bad(TIMELINE, &e))?;
            prune_scenes(&mut project);
            Ok((project, results))
        })?;
        Ok(json!({
            "id": id,
            "applied": results.len(),
            "results": results,
            "duration": project.spec.duration(),
            "timeline": timeline_digest(&project.spec),
        }))
    }
}

/// Scene code of shots that no longer exist goes with them (the store refuses orphans).
fn prune_scenes(project: &mut VideoProject) {
    let ids: Vec<&str> = project.spec.shots.iter().map(|s| s.id.as_str()).collect();
    project.scenes.retain(|id, _| ids.contains(&id.as_str()));
}

fn clip_digest(clip: &Clip) -> Value {
    let mut out = json!({
        "id": clip.id,
        "kind": clip.kind,
        "name": clip.name,
        "start": clip.start,
        "end": clip.end(),
        "trimIn": clip.trim_in,
    });
    let map = out.as_object_mut().expect("object");
    if let Some(shot) = &clip.shot_id {
        map.insert("shotId".into(), json!(shot));
    }
    if let Some(asset) = &clip.asset_path {
        map.insert("asset".into(), json!(asset));
    }
    if let Some(text) = &clip.text {
        map.insert("text".into(), json!(text.content));
    }
    if matches!(clip.kind, ClipKind::Audio | ClipKind::Video) {
        map.insert("volume".into(), json!(clip.volume));
        map.insert("muted".into(), json!(clip.muted));
    }
    if !clip.effects.is_empty() {
        let fx: Vec<Value> = clip
            .effects
            .iter()
            .map(|e| json!({ "id": e.id, "kind": e.kind }))
            .collect();
        map.insert("effects".into(), json!(fx));
    }
    if !clip.keyframes.is_empty() {
        let kf: Vec<Value> = clip
            .keyframes
            .iter()
            .map(|(k, v)| json!({ "property": k, "count": v.len() }))
            .collect();
        map.insert("keyframes".into(), json!(kf));
    }
    out
}

/// A compact picture of the timeline for the agent: tracks bottom first, clips with their times, effects, keyframes.
pub(super) fn timeline_digest(spec: &VideoSpec) -> Value {
    let tracks: Vec<Value> = spec
        .tracks
        .iter()
        .map(|t| json!({ "id": t.id, "name": t.name, "hidden": t.hidden, "clips": t.clips.iter().map(clip_digest).collect::<Vec<_>>() }))
        .collect();
    json!({ "tracks": tracks, "transitions": spec.transitions })
}

fn catalogue_json() -> Value {
    let cat = catalogue();
    let effects: Vec<Value> = cat
        .effects
        .iter()
        .map(|e| {
            json!({
                "kind": e.kind,
                "label": e.label,
                "clipKinds": e.clip_kinds,
                "easing": e.easing,
                "variant": e.variant,
                "params": e.params.iter().map(|p| json!({ "key": p.key, "min": p.min, "max": p.max, "default": p.default })).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "clipKinds": ["scene", "video", "image", "text", "audio"],
        "effects": effects,
        "textVariants": cat.text_variants,
        "transitions": cat.transitions.iter().map(|t| json!({ "kind": t.kind, "label": t.label })).collect::<Vec<_>>(),
        "transitionSeconds": { "min": cat.transition_duration.min, "max": cat.transition_duration.max, "default": cat.transition_duration.default },
        "easings": presets::catalogue().easings,
        "keyframeProperties": {
            "layout": cat.layout_properties,
            "text": cat.text_properties,
            "audio": cat.audio_properties,
            "scene": "param.<key> of the shot's sliders",
            "effect": "fx.<effectId>.<param>"
        },
        "notes": [
            "Keyframe times are seconds from the start of the clip; a value is held before the first and after the last keyframe.",
            "volume is 0 to 2 (1 as recorded); fadeIn and fadeOut work on audio clips too.",
            "A transition needs two clips that touch on one track (from ends where to starts)."
        ]
    })
}
