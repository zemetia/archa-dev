//! Tool-shaped input (what the agent sends) merged into a project. Pure: no disk, no clock, so it is unit tested.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::aspect::DEFAULT_RESOLUTION;
use crate::error::{Result, VideoError};
use crate::presets;
use crate::spec::{
    Aspect, AssetRef, CameraSpec, ParamSpec, Shot, VideoProject, VideoSpec, VideoStyle,
};

/// Both sides at least this long read as a pixel size (`1080x1920`), not as a ratio (`16:9`).
const PIXEL_SIZE_MIN: u32 = 144;

#[derive(Debug, Default, Deserialize)]
pub struct CameraPatch {
    pub preset: Option<String>,
    pub speed: Option<f64>,
    pub distance: Option<f64>,
    pub easing: Option<String>,
    pub extra: Option<BTreeMap<String, f64>>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ShotPatch {
    pub id: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub duration: Option<f64>,
    pub camera: Option<CameraPatch>,
    pub params: Option<Vec<ParamSpec>>,
    pub assets: Option<Vec<AssetRef>>,
    /// Scene code; omitted = keep the shot's current code.
    pub code: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoPatch {
    pub name: Option<String>,
    pub prompt: Option<String>,
    /// `"9:16"` or `"1280x720"`.
    pub aspect: Option<String>,
    /// Pixels of the short side: 240 to 2160 (1080 = 1080p, 2160 = 4K).
    pub resolution: Option<u32>,
    pub fps: Option<u32>,
    pub style: Option<VideoStyle>,
    pub shots: Option<Vec<ShotPatch>>,
    pub remove_shots: Option<Vec<String>>,
}

/// Applies `patch` to `base`, or builds a new project (`id`) when there is no base. Does not validate: the store does,
/// so one error lists every problem.
pub fn apply(base: Option<VideoProject>, id: &str, patch: VideoPatch) -> Result<VideoProject> {
    let mut project = base.unwrap_or_else(|| blank(id));
    let spec = &mut project.spec;
    if let Some(name) = patch.name {
        spec.name = name;
    }
    if let Some(prompt) = patch.prompt {
        spec.prompt = prompt;
    }
    if let Some(text) = patch.aspect {
        spec.aspect = Aspect::parse(&text).ok_or_else(|| {
            VideoError::Invalid(format!("aspect \"{text}\" must look like 9:16 or 1280x720"))
        })?;
        // "1080x1920" is a pixel size: it also picks the resolution unless one is given.
        if patch.resolution.is_none()
            && spec.aspect.width >= PIXEL_SIZE_MIN
            && spec.aspect.height >= PIXEL_SIZE_MIN
        {
            spec.resolution = spec.aspect.width.min(spec.aspect.height);
        }
    }
    if let Some(resolution) = patch.resolution {
        spec.resolution = resolution;
    }
    if let Some(fps) = patch.fps {
        spec.fps = fps;
    }
    if let Some(style) = patch.style {
        spec.style = style;
    }
    for shot in patch.shots.unwrap_or_default() {
        merge_shot(&mut project, shot)?;
    }
    for gone in patch.remove_shots.unwrap_or_default() {
        project.spec.shots.retain(|s| s.id != gone);
        project.scenes.remove(&gone);
    }
    crate::upgrade::upgrade(&mut project.spec);
    Ok(project)
}

fn blank(id: &str) -> VideoProject {
    VideoProject {
        spec: VideoSpec {
            id: id.to_owned(),
            name: "Untitled video".to_owned(),
            prompt: String::new(),
            aspect: Aspect {
                width: 9,
                height: 16,
            },
            resolution: DEFAULT_RESOLUTION,
            fps: 30,
            style: VideoStyle::default(),
            shots: Vec::new(),
            version: crate::spec::SPEC_VERSION,
            tracks: Vec::new(),
            transitions: Vec::new(),
            poster: None,
        },
        scenes: BTreeMap::new(),
    }
}

fn merge_shot(project: &mut VideoProject, patch: ShotPatch) -> Result<()> {
    let existing = project.spec.shots.iter().position(|s| s.id == patch.id);
    let is_new = existing.is_none();
    if is_new && patch.code.is_none() {
        return Err(VideoError::Invalid(format!(
            "new shot \"{}\" needs `code`",
            patch.id
        )));
    }
    let base = existing.map_or_else(|| new_shot(&patch), |i| Ok(project.spec.shots[i].clone()))?;
    let shot = Shot {
        id: patch.id.clone(),
        title: patch.title.unwrap_or(base.title),
        description: patch.description.unwrap_or(base.description),
        duration: patch.duration.unwrap_or(base.duration),
        camera: merge_camera(base.camera, patch.camera),
        params: patch.params.unwrap_or(base.params),
        assets: patch.assets.unwrap_or(base.assets),
    };
    match existing {
        Some(i) => {
            let old = project.spec.shots[i].duration;
            let new = shot.duration;
            project.spec.shots[i] = shot;
            crate::upgrade::retime_shot(&mut project.spec, &patch.id, old, new);
        }
        None => project.spec.shots.push(shot),
    }
    if let Some(code) = patch.code {
        project.scenes.insert(patch.id, code);
    }
    Ok(())
}

/// Defaults for a shot the agent adds; `duration` and `camera` are required so nothing is guessed silently.
fn new_shot(patch: &ShotPatch) -> Result<Shot> {
    let Some(duration) = patch.duration else {
        return Err(VideoError::Invalid(format!(
            "new shot \"{}\" needs `duration`",
            patch.id
        )));
    };
    if patch
        .camera
        .as_ref()
        .and_then(|c| c.preset.as_ref())
        .is_none()
    {
        return Err(VideoError::Invalid(format!(
            "new shot \"{}\" needs `camera.preset`",
            patch.id
        )));
    }
    Ok(Shot {
        id: patch.id.clone(),
        title: patch.id.clone(),
        description: String::new(),
        duration,
        camera: CameraSpec {
            preset: String::new(),
            speed: 1.0,
            distance: 1.0,
            easing: "easeInOut".to_owned(),
            extra: BTreeMap::new(),
        },
        params: Vec::new(),
        assets: Vec::new(),
    })
}

fn merge_camera(mut camera: CameraSpec, patch: Option<CameraPatch>) -> CameraSpec {
    let Some(patch) = patch else { return camera };
    if let Some(preset) = patch.preset {
        if preset != camera.preset {
            // A new preset starts from its own defaults, not the previous preset's numbers.
            camera.extra = presets::preset(&preset)
                .map(|p| p.extra.clone())
                .unwrap_or_default();
        }
        camera.preset = preset;
    }
    if let Some(v) = patch.speed {
        camera.speed = v;
    }
    if let Some(v) = patch.distance {
        camera.distance = v;
    }
    if let Some(v) = patch.easing {
        camera.easing = v;
    }
    if let Some(extra) = patch.extra {
        camera.extra.extend(extra);
    }
    camera
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patch(json: &str) -> VideoPatch {
        serde_json::from_str(json).unwrap()
    }

    const CREATE: &str = r#"{
        "name": "Perfume", "aspect": "9:16",
        "shots": [{ "id": "s1", "duration": 3, "camera": { "preset": "orbit" },
                    "code": "function renderAt(t, ctx) {}" }]
    }"#;

    #[test]
    fn create_fills_defaults_and_camera_extras() {
        let p = apply(None, "v1", patch(CREATE)).unwrap();
        assert_eq!(p.spec.name, "Perfume");
        assert_eq!(
            p.spec.aspect,
            Aspect {
                width: 9,
                height: 16
            }
        );
        let cam = &p.spec.shots[0].camera;
        assert_eq!(
            (cam.speed, cam.distance, cam.easing.as_str()),
            (1.0, 1.0, "easeInOut")
        );
        assert_eq!(cam.extra.get("degrees"), Some(&90.0));
        assert!(p.scenes.contains_key("s1"));
    }

    #[test]
    fn update_keeps_code_when_omitted() {
        let base = apply(None, "v1", patch(CREATE)).unwrap();
        let p = apply(
            Some(base),
            "v1",
            patch(r#"{ "shots": [{ "id": "s1", "duration": 5 }] }"#),
        )
        .unwrap();
        assert_eq!(p.spec.shots[0].duration, 5.0);
        assert_eq!(p.scenes["s1"], "function renderAt(t, ctx) {}");
    }

    #[test]
    fn changing_the_preset_resets_its_extras() {
        let base = apply(None, "v1", patch(CREATE)).unwrap();
        let p = apply(
            Some(base),
            "v1",
            patch(r#"{ "shots": [{ "id": "s1", "camera": { "preset": "crane" } }] }"#),
        )
        .unwrap();
        let cam = &p.spec.shots[0].camera;
        assert_eq!(cam.preset, "crane");
        assert!(cam.extra.contains_key("lift") && !cam.extra.contains_key("degrees"));
    }

    #[test]
    fn a_new_shot_needs_code_duration_and_preset() {
        let base = apply(None, "v1", patch(CREATE)).unwrap();
        for bad in [
            r#"{ "shots": [{ "id": "s2", "duration": 2, "camera": { "preset": "orbit" } }] }"#,
            r#"{ "shots": [{ "id": "s2", "camera": { "preset": "orbit" }, "code": "function renderAt(){}" }] }"#,
            r#"{ "shots": [{ "id": "s2", "duration": 2, "code": "function renderAt(){}" }] }"#,
        ] {
            assert!(
                apply(Some(base.clone()), "v1", patch(bad)).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn remove_shots_drops_spec_and_code() {
        let base = apply(None, "v1", patch(CREATE)).unwrap();
        let p = apply(Some(base), "v1", patch(r#"{ "removeShots": ["s1"] }"#)).unwrap();
        assert!(p.spec.shots.is_empty() && p.scenes.is_empty());
    }

    #[test]
    fn resolution_and_pixel_size_patches() {
        let p = apply(
            None,
            "v1",
            patch(r#"{ "aspect": "9:16", "resolution": 2160 }"#),
        )
        .unwrap();
        assert_eq!(p.spec.resolution, 2160);
        let p = apply(Some(p), "v1", patch(r#"{ "aspect": "1080x1920" }"#)).unwrap();
        assert_eq!((p.spec.aspect.width, p.spec.resolution), (1080, 1080));
        let p = apply(Some(p), "v1", patch(r#"{ "aspect": "16:9" }"#)).unwrap();
        assert_eq!(
            p.spec.resolution, 1080,
            "a plain ratio keeps the resolution"
        );
    }

    #[test]
    fn bad_aspect_text_is_an_error() {
        assert!(apply(None, "v1", patch(r#"{ "aspect": "wide" }"#)).is_err());
    }
}
