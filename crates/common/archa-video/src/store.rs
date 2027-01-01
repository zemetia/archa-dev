//! Video projects on disk: `<root>/<id>/video.json` (spec) and `<root>/<id>/scenes/<shot>.js` (code).
//! Big files (pictures, renders) go to the separate cache dir, never into the project.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use archa_core::Id;
use serde::{Deserialize, Serialize};

use crate::error::{Result, VideoError};
use crate::spec::{Aspect, VideoProject, VideoSpec};
use crate::validate::{is_safe_id, validate_scene_code, validate_spec};

const SPEC_FILE: &str = "video.json";
const SCENES_DIR: &str = "scenes";

/// One row of the project list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct VideoSummary {
    pub id: String,
    pub name: String,
    pub aspect: Aspect,
    pub shots: u32,
    pub duration: f64,
}

#[derive(Clone, Debug)]
pub struct VideoStore {
    root: PathBuf,
    cache: PathBuf,
}

impl VideoStore {
    #[must_use]
    pub fn new(root: PathBuf, cache: PathBuf) -> Self {
        Self { root, cache }
    }

    #[must_use]
    pub fn new_id() -> String {
        format!("v-{}", &Id::new().as_str().replace('-', "")[..10])
    }

    /// Folder for a project's pictures and renders (`<cache>/<id>`); not part of the project.
    pub fn cache_dir(&self, id: &str) -> Result<PathBuf> {
        Self::check_id(id)?;
        Ok(self.cache.join(id))
    }

    fn dir(&self, id: &str) -> Result<PathBuf> {
        Self::check_id(id)?;
        Ok(self.root.join(id))
    }

    fn check_id(id: &str) -> Result<()> {
        if is_safe_id(id) {
            Ok(())
        } else {
            Err(VideoError::Invalid(format!("bad video id \"{id}\"")))
        }
    }

    /// Validates then writes the project; a shot without code keeps the code already stored.
    pub fn save(&self, project: &VideoProject) -> Result<()> {
        let mut issues = validate_spec(&project.spec);
        for (shot_id, code) in &project.scenes {
            if !project.spec.shots.iter().any(|s| &s.id == shot_id) {
                issues.push(format!("scene code for unknown shot \"{shot_id}\""));
            }
            issues.extend(
                validate_scene_code(code)
                    .into_iter()
                    .map(|i| format!("shot \"{shot_id}\": {i}")),
            );
        }
        if !issues.is_empty() {
            return Err(VideoError::Invalid(issues.join("; ")));
        }
        let dir = self.dir(&project.spec.id)?;
        let scenes = dir.join(SCENES_DIR);
        fs::create_dir_all(&scenes).map_err(|e| VideoError::io(&scenes, &e))?;
        for (shot_id, code) in &project.scenes {
            write_atomic(&scenes.join(format!("{shot_id}.js")), code.as_bytes())?;
        }
        let json = serde_json::to_vec_pretty(&project.spec)
            .map_err(|e| VideoError::Json(e.to_string()))?;
        write_atomic(&dir.join(SPEC_FILE), &json)?;
        Self::prune_scenes(&project.spec, &scenes)
    }

    /// Removes code files of shots that no longer exist.
    fn prune_scenes(spec: &VideoSpec, scenes: &Path) -> Result<()> {
        let Ok(entries) = fs::read_dir(scenes) else {
            return Ok(());
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            // Dot files are temp files of a save that is still running.
            if !stem.starts_with('.') && !spec.shots.iter().any(|s| s.id == stem) {
                fs::remove_file(&path).map_err(|e| VideoError::io(&path, &e))?;
            }
        }
        Ok(())
    }

    pub fn load(&self, id: &str) -> Result<VideoProject> {
        let dir = self.dir(id)?;
        let spec_path = dir.join(SPEC_FILE);
        let bytes = fs::read(&spec_path).map_err(|_| VideoError::NotFound(id.to_owned()))?;
        let mut spec: VideoSpec =
            serde_json::from_slice(&bytes).map_err(|e| VideoError::Json(e.to_string()))?;
        // Fields a newer format added would be dropped by the next save: refuse instead of downgrading silently.
        if spec.version > crate::spec::SPEC_VERSION {
            return Err(VideoError::Invalid(format!(
                "video \"{id}\" was made by a newer ArchaDev (format {}); update the app to open it",
                spec.version
            )));
        }
        crate::upgrade::upgrade(&mut spec);
        let mut scenes = BTreeMap::new();
        for shot in &spec.shots {
            let path = dir.join(SCENES_DIR).join(format!("{}.js", shot.id));
            if let Ok(code) = fs::read_to_string(&path) {
                scenes.insert(shot.id.clone(), code);
            }
        }
        Ok(VideoProject { spec, scenes })
    }

    pub fn list(&self) -> Result<Vec<VideoSummary>> {
        let Ok(entries) = fs::read_dir(&self.root) else {
            return Ok(Vec::new());
        };
        let mut out: Vec<VideoSummary> = entries
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(str::to_owned))
            .filter_map(|id| self.load(&id).ok())
            .map(|p| VideoSummary {
                id: p.spec.id.clone(),
                name: p.spec.name.clone(),
                aspect: p.spec.aspect,
                shots: u32::try_from(p.spec.shots.len()).unwrap_or(u32::MAX),
                duration: p.spec.duration(),
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        Ok(out)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let dir = self.dir(id)?;
        if dir.is_dir() {
            fs::remove_dir_all(&dir).map_err(|e| VideoError::io(&dir, &e))?;
        }
        Ok(())
    }
}

/// Writes to a unique temp file next to `path`, flushes it to disk, then renames it over `path`, so a crash or
/// power loss mid-write leaves the previous file intact and two saves of one project never share a temp file.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write as _;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", VideoStore::new_id()));
    let written = fs::File::create(&tmp).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    if let Err(e) = written.and_then(|()| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(VideoError::io(path, &e));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{CameraSpec, Shot, VideoStyle};

    fn project(id: &str) -> VideoProject {
        let shot = Shot {
            id: "s1".to_owned(),
            title: "One".to_owned(),
            description: String::new(),
            duration: 2.0,
            camera: CameraSpec {
                preset: "orbit".to_owned(),
                speed: 1.0,
                distance: 1.0,
                easing: "linear".to_owned(),
                extra: BTreeMap::new(),
            },
            params: Vec::new(),
            assets: Vec::new(),
        };
        VideoProject {
            spec: VideoSpec {
                id: id.to_owned(),
                name: "Demo".to_owned(),
                prompt: String::new(),
                aspect: Aspect {
                    width: 16,
                    height: 9,
                },
                resolution: 1080,
                fps: 30,
                style: VideoStyle::ThreeD,
                shots: vec![shot],
                version: crate::spec::SPEC_VERSION,
                tracks: Vec::new(),
                transitions: Vec::new(),
                poster: None,
            },
            scenes: BTreeMap::from([("s1".to_owned(), "function renderAt(t, ctx) {}".to_owned())]),
        }
    }

    fn store(dir: &tempfile::TempDir) -> VideoStore {
        VideoStore::new(dir.path().join("videos"), dir.path().join("cache"))
    }

    #[test]
    fn save_then_load_round_trips() {
        let tmp = tempfile::tempdir().unwrap();
        let store = store(&tmp);
        let mut p = project("v1");
        crate::upgrade::upgrade(&mut p.spec);
        store.save(&p).unwrap();
        assert_eq!(store.load("v1").unwrap(), p);
        assert_eq!(store.list().unwrap().len(), 1);
    }

    #[test]
    fn a_full_timeline_survives_save_and_load() {
        use crate::timeline::{Clip, ClipKind, ClipLayout, TextStyle, Track};
        let tmp = tempfile::tempdir().unwrap();
        let store = store(&tmp);
        let mut p = project("v1");
        crate::upgrade::upgrade(&mut p.spec);
        let clip = |id: &str, kind, start| Clip {
            id: id.to_owned(),
            kind,
            name: id.to_owned(),
            start,
            duration: 1.5,
            trim_in: 0.25,
            shot_id: None,
            source_duration: Some(4.0),
            asset_path: Some("video/a.mp4".to_owned()),
            text: None,
            layout: ClipLayout {
                x: 0.3,
                y: 0.6,
                scale: 1.5,
                rotation: 12.0,
                opacity: 0.8,
            },
            keyframes: std::collections::BTreeMap::new(),
            effects: Vec::new(),
            volume: 1.0,
            muted: false,
        };
        let mut text = clip("title", ClipKind::Text, 0.5);
        text.asset_path = None;
        text.source_duration = None;
        text.text = Some(TextStyle {
            content: "Hello
world"
                .to_owned(),
            size: 0.08,
            color: "#ffcc00".to_owned(),
            weight: 700,
        });
        p.spec.tracks.push(Track {
            id: "t2".to_owned(),
            name: "Overlay".to_owned(),
            hidden: true,
            clips: vec![text, clip("vid", ClipKind::Video, 2.5)],
        });
        store.save(&p).unwrap();
        assert_eq!(store.load("v1").unwrap(), p);
    }

    #[test]
    fn an_old_project_file_opens_with_its_timeline_built() {
        let tmp = tempfile::tempdir().unwrap();
        let store = store(&tmp);
        let mut old = project("v1");
        old.spec.version = 1; // shots only, as written before the timeline existed
        store.save(&old).unwrap();
        let loaded = store.load("v1").unwrap();
        assert_eq!(loaded.spec.version, crate::spec::SPEC_VERSION);
        assert_eq!(loaded.spec.tracks[0].clips.len(), 1);
        assert!((loaded.spec.duration() - 2.0).abs() < 1e-9);
    }

    #[test]
    fn a_project_from_a_newer_app_is_refused_not_downgraded() {
        let tmp = tempfile::tempdir().unwrap();
        let store = store(&tmp);
        let mut newer = project("v9");
        newer.spec.version = crate::spec::SPEC_VERSION + 1;
        assert!(
            store.save(&newer).is_err(),
            "a newer format must not be written"
        );
        let dir = tmp.path().join("videos/v9");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(SPEC_FILE),
            serde_json::to_vec(&newer.spec).unwrap(),
        )
        .unwrap();
        let err = store.load("v9").unwrap_err().to_string();
        assert!(err.contains("newer ArchaDev"), "{err}");
    }

    #[test]
    fn invalid_code_is_refused_and_nothing_is_written() {
        let tmp = tempfile::tempdir().unwrap();
        let store = store(&tmp);
        let mut p = project("v1");
        p.scenes.insert(
            "s1".to_owned(),
            "function renderAt(){ Date.now(); }".to_owned(),
        );
        assert!(matches!(store.save(&p), Err(VideoError::Invalid(_))));
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn path_tricks_in_ids_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let store = store(&tmp);
        assert!(store.load("../secret").is_err());
        assert!(store.delete("a/b").is_err());
    }

    #[test]
    fn removed_shots_lose_their_code_file() {
        let tmp = tempfile::tempdir().unwrap();
        let store = store(&tmp);
        let mut p = project("v1");
        store.save(&p).unwrap();
        p.spec.shots[0].id = "s2".to_owned();
        p.scenes = BTreeMap::from([("s2".to_owned(), "function renderAt(){}".to_owned())]);
        store.save(&p).unwrap();
        assert!(!tmp.path().join("videos/v1/scenes/s1.js").exists());
        assert_eq!(store.load("v1").unwrap().scenes.len(), 1);
    }

    #[test]
    fn delete_removes_the_project() {
        let tmp = tempfile::tempdir().unwrap();
        let store = store(&tmp);
        store.save(&project("v1")).unwrap();
        store.delete("v1").unwrap();
        assert!(matches!(store.load("v1"), Err(VideoError::NotFound(_))));
    }
}
