//! Video AI MCP tools (`video_create`, `video_update`, `video_get`, `video_list`, `video_export`).
//! They only read and write the project store; rendering and encoding happen in the studio webview.

use std::path::PathBuf;

use archa_tools::{ToolError, ToolInfo, ToolScope};
use archa_video::aspect::{MAX_RESOLUTION, MIN_RESOLUTION};
use archa_video::encode::{ExportIntent, VideoFormat};
use archa_video::patch::{self, VideoPatch};
use archa_video::{Aspect, VideoStore};
use serde_json::{Value, json};

use super::timeline_tools::{self, TIMELINE, is_timeline_tool, timeline_digest};
use crate::{Api, Result};

const CREATE: &str = "video_create";
const UPDATE: &str = "video_update";
const GET: &str = "video_get";
const LIST: &str = "video_list";
const EXPORT: &str = "video_export";
const ADD_PICTURE: &str = "video_add_picture";

pub(crate) fn is_video_tool(name: &str) -> bool {
    matches!(name, CREATE | UPDATE | GET | LIST | EXPORT | ADD_PICTURE) || is_timeline_tool(name)
}

/// Tools that change what the studio shows, so the desktop refreshes it (see the IPC server).
pub(crate) fn changes_studio(name: &str) -> bool {
    matches!(name, CREATE | UPDATE | EXPORT | TIMELINE)
}

fn shot_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "Letters, digits, - and _ (e.g. hero)" },
            "title": { "type": "string" },
            "description": { "type": "string", "description": "What the shot shows (storyboard text)" },
            "duration": { "type": "number", "description": "Seconds, 0.5 to 60" },
            "camera": { "type": "object", "description": "preset (dolly-in, dolly-out, orbit, crane, push-in, whip-pan, handheld, slow-drift, rack-focus, fly-through), speed 0.1-3, distance 0.1-3, easing (linear, easeIn, easeOut, easeInOut, cubic, expo), extra {degrees|lift|shake|from|to|length}" },
            "params": { "type": "array", "description": "Sliders/colours the scene reads as ctx.params[key]: { key, label, value: number or \"#rrggbb\", min?, max?, step? }" },
            "assets": { "type": "array", "description": "Pictures: { name, file, depth? }" },
            "code": { "type": "string", "description": "Scene JavaScript defining function renderAt(t, ctx) (and optionally setup(ctx)). Omit to keep the shot's current code." }
        },
        "required": ["id"]
    })
}

fn patch_properties() -> Value {
    json!({
        "name": { "type": "string" },
        "prompt": { "type": "string", "description": "The person's request, kept for reference" },
        "aspect": { "type": "string", "description": "Frame ratio: 9:16, 1:1, 4:5, 3:4, 4:3, 16:9, 21:9 or any W:H. A pixel size such as 1080x1920 also sets the resolution. Changing it never changes the scene." },
        "resolution": { "type": "integer", "minimum": 240, "maximum": 2160, "description": "Pixels of the SHORT side of the export: 480, 720, 1080 (default), 1440, 2160 (4K). 16:9 at 1080 is 1920x1080, 9:16 at 1080 is 1080x1920. Sizes are made even; the long side is capped at 4096." },
        "fps": { "type": "integer", "enum": [24, 30, 60] },
        "style": { "type": "string", "enum": ["3d", "2.5d"] },
        "shots": { "type": "array", "items": shot_schema() },
        "removeShots": { "type": "array", "items": { "type": "string" } }
    })
}

pub(crate) fn list() -> Vec<ToolInfo> {
    let id = json!({ "type": "string", "description": "Video id; default the video open in the studio" });
    let mut create_props = patch_properties();
    let mut update_props = patch_properties();
    update_props["id"] = id.clone();
    create_props["name"]["description"] = json!("Title of the video");
    vec![
        ToolInfo {
            name: CREATE,
            description: "Create a Video AI project: a storyboard of shots, each with three.js scene code driven only by time t (read the design-video skill first). Validates everything and returns { id } or the list of problems.",
            input_schema: json!({ "type": "object", "properties": create_props, "required": ["name", "aspect", "shots"] }),
            scope: ToolScope::Global,
        },
        ToolInfo {
            name: UPDATE,
            description: "Change a Video AI project. Shots are merged by id (omit `code` to keep the scene code; use it for slider-level changes), new ids are added, `removeShots` deletes.",
            input_schema: json!({ "type": "object", "properties": update_props }),
            scope: ToolScope::Global,
        },
        ToolInfo {
            name: GET,
            description: "Read a Video AI project: the spec plus every shot's scene code, and `timeline`: tracks, clips (ids, times, assets, effects, keyframes) and transitions. Call it before revising; edit the timeline with video_timeline.",
            input_schema: json!({ "type": "object", "properties": { "id": id.clone() } }),
            scope: ToolScope::Global,
        },
        ToolInfo {
            name: LIST,
            description: "List the Video AI projects.",
            input_schema: json!({ "type": "object", "properties": {} }),
            scope: ToolScope::Global,
        },
        ToolInfo {
            name: ADD_PICTURE,
            description: "Copy a picture (png, jpg or webp, up to 25 MB) into the asset library (images/). Returns `file`, a library path such as images/photo.png; then call video_update with a shot `assets` entry { name, file, depth } that the scene reads via ctx.assets[name]. Use it for 2.5D shots built from a photo.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "id": id,
                    "path": { "type": "string", "description": "Absolute path of the picture on this computer" }
                },
                "required": ["path"]
            }),
            scope: ToolScope::Global,
        },
        ToolInfo {
            name: EXPORT,
            description: "Export a video to MP4 or GIF. The open studio renders frame by frame and FFmpeg encodes; the person sees a progress toast and an OS notification. Returns the planned file path and size.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "id": id,
                    "format": { "type": "string", "enum": ["mp4", "gif"] },
                    "shortSide": { "type": "integer", "description": "Pixels of the shorter side; default the project's resolution" },
                    "path": { "type": "string", "description": "Output file; default <data dir>/assets/generated/video" }
                },
                "required": ["format"]
            }),
            scope: ToolScope::Global,
        },
    ]
    .into_iter()
    .chain(timeline_tools::list())
    .collect()
}

impl Api {
    pub(crate) fn call_video_tool(&self, name: &str, input: &Value) -> Result<Value> {
        match name {
            CREATE => self.tool_video_create(input),
            UPDATE => self.tool_video_update(input),
            GET => self.tool_video_get(input),
            LIST => Ok(serde_json::to_value(self.video_list()?)?),
            EXPORT => self.tool_video_export(input),
            ADD_PICTURE => self.tool_video_add_picture(input),
            t if is_timeline_tool(t) => self.call_timeline_tool(t, input),
            other => Err(ToolError::Unknown(other.to_owned()).into()),
        }
    }

    fn tool_video_create(&self, input: &Value) -> Result<Value> {
        let patch: VideoPatch = serde_json::from_value(input.clone())?;
        let id = VideoStore::new_id();
        let project = patch::apply(None, &id, patch)?;
        self.video_save(&project)?;
        self.video_set_active(Some(id.clone()));
        Ok(json!({
            "id": id,
            "shots": project.spec.shots.len(),
            "duration": project.spec.duration(),
            "note": "Created. The studio shows it; ask the person for changes or call video_export."
        }))
    }

    fn tool_video_update(&self, input: &Value) -> Result<Value> {
        let id = self.video_target(input)?;
        let patch: VideoPatch = serde_json::from_value(input.clone())?;
        let (project, ()) = self.video_edit(&id, |current| {
            Ok((patch::apply(Some(current), &id, patch)?, ()))
        })?;
        Ok(
            json!({ "id": id, "shots": project.spec.shots.len(), "duration": project.spec.duration() }),
        )
    }

    fn tool_video_add_picture(&self, input: &Value) -> Result<Value> {
        let id = self.video_target(input)?;
        let path = input
            .get("path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .ok_or_else(|| bad(ADD_PICTURE, "`path` is required"))?;
        let file = self.video_import_asset(&id, &PathBuf::from(path))?;
        Ok(json!({ "id": id, "file": file }))
    }

    fn tool_video_get(&self, input: &Value) -> Result<Value> {
        let id = self.video_target(input)?;
        let project = self.video_get(&id)?;
        let mut out = serde_json::to_value(&project)?;
        if let Some(map) = out.as_object_mut() {
            map.insert("timeline".to_owned(), timeline_digest(&project.spec));
            map.insert("duration".to_owned(), json!(project.spec.duration()));
        }
        Ok(out)
    }

    fn tool_video_export(&self, input: &Value) -> Result<Value> {
        let id = self.video_target(input)?;
        let project = self.video_get(&id)?;
        let format = match input.get("format").and_then(Value::as_str) {
            Some("mp4") => VideoFormat::Mp4,
            Some("gif") => VideoFormat::Gif,
            _ => return Err(bad(EXPORT, "`format` must be mp4 or gif")),
        };
        let short_side = input
            .get("shortSide")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(project.spec.resolution);
        if !(MIN_RESOLUTION..=MAX_RESOLUTION).contains(&short_side) {
            return Err(bad(
                EXPORT,
                &format!("shortSide must be between {MIN_RESOLUTION} and {MAX_RESOLUTION}"),
            ));
        }
        let Some((width, height)) = project.spec.aspect.pixels(short_side) else {
            return Err(bad(EXPORT, "shortSide does not give a usable frame size"));
        };
        let path = match input.get("path").and_then(Value::as_str) {
            Some(p) if !p.trim().is_empty() => PathBuf::from(p),
            _ => self.default_video_path(&project.spec.name, project.spec.aspect, format)?,
        };
        self.video.park_intent(ExportIntent {
            video_id: id.clone(),
            format,
            short_side,
            path: path.display().to_string(),
        });
        Ok(json!({
            "id": id,
            "status": "requested",
            "path": path.display().to_string(),
            "width": width,
            "height": height,
            "frames": (project.spec.duration() * f64::from(project.spec.fps)).round(),
            "note": "The ArchaDev studio renders and encodes now; it must be open. The person gets a toast and a notification."
        }))
    }

    pub(super) fn video_target(&self, input: &Value) -> Result<String> {
        match input
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(id) => Ok(id.to_owned()),
            None => self
                .video
                .active()
                .ok_or_else(|| bad("video", "no `id` given and no video is open in the studio")),
        }
    }

    fn default_video_path(
        &self,
        name: &str,
        aspect: Aspect,
        format: VideoFormat,
    ) -> Result<PathBuf> {
        let base = match &self.data_dir {
            Some(dir) => dir.clone(),
            None => Self::default_data_dir()?,
        };
        let slug = crate::website_slug(name);
        let file = format!(
            "{slug}-{}.{}",
            aspect.label().replace(':', "x"),
            format.extension()
        );
        Ok(base
            .join("assets")
            .join("generated")
            .join("video")
            .join(file))
    }
}

pub(super) fn bad(tool: &'static str, reason: &str) -> crate::ApiError {
    ToolError::BadInput {
        tool,
        reason: reason.to_owned(),
    }
    .into()
}
