//! Project actions of the video toolbar: new, rename, duplicate.

use std::collections::BTreeMap;

use archa_video::spec::{Aspect, CameraSpec, SPEC_VERSION, Shot, VideoSpec, VideoStyle};
use archa_video::{VideoProject, VideoStore};

use crate::{Api, ApiError, Result};

const BLANK_CODE: &str = "function renderAt(t, ctx) {}\n";
const BLANK_SECONDS: f64 = 5.0;

impl Api {
    /// A new project: 9:16, one black 5 s scene to put pictures, video and text over.
    pub fn video_new(&self, name: &str) -> Result<VideoProject> {
        let id = VideoStore::new_id();
        let mut spec = VideoSpec {
            id,
            name: clean_name(name)?,
            prompt: String::new(),
            aspect: Aspect {
                width: 9,
                height: 16,
            },
            resolution: archa_video::aspect::DEFAULT_RESOLUTION,
            fps: 30,
            style: VideoStyle::default(),
            shots: vec![Shot {
                id: "s1".to_owned(),
                title: "Background".to_owned(),
                description: String::new(),
                duration: BLANK_SECONDS,
                camera: CameraSpec {
                    preset: "dolly-in".to_owned(),
                    speed: 1.0,
                    distance: 0.1,
                    easing: "linear".to_owned(),
                    extra: BTreeMap::new(),
                },
                params: Vec::new(),
                assets: Vec::new(),
            }],
            version: SPEC_VERSION,
            tracks: Vec::new(),
            transitions: Vec::new(),
            poster: None,
        };
        archa_video::upgrade::upgrade(&mut spec);
        let project = VideoProject {
            spec,
            scenes: BTreeMap::from([("s1".to_owned(), BLANK_CODE.to_owned())]),
        };
        self.video_save(&project)?;
        Ok(project)
    }

    pub fn video_rename(&self, id: &str, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        self.video_edit(id, |mut project| {
            project.spec.name = name;
            Ok((project, ()))
        })
        .map(|_| ())
    }

    /// Copies a project (spec and scene code) under a new id as "<name> copy".
    pub fn video_duplicate(&self, id: &str) -> Result<VideoProject> {
        let mut project = self.video_get(id)?;
        project.spec.id = VideoStore::new_id();
        project.spec.name = format!("{} copy", project.spec.name);
        self.video_save(&project)?;
        Ok(project)
    }
}

fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(ApiError::Unsupported(
            "a project name needs 1 to 80 characters".to_owned(),
        ));
    }
    Ok(name.to_owned())
}

#[cfg(test)]
mod tests {
    use crate::Api;

    #[test]
    fn new_rename_duplicate_round_trip() {
        let api = Api::in_memory().unwrap();
        let made = api.video_new("  Promo ").unwrap();
        assert_eq!(made.spec.name, "Promo");
        assert_eq!(made.spec.tracks[0].clips.len(), 1);
        api.video_rename(&made.spec.id, "Promo v2").unwrap();
        let copy = api.video_duplicate(&made.spec.id).unwrap();
        assert_eq!(copy.spec.name, "Promo v2 copy");
        assert_ne!(copy.spec.id, made.spec.id);
        assert_eq!(api.video_list().unwrap().len(), 2);
        assert!(api.video_rename(&made.spec.id, "  ").is_err());
    }
}
