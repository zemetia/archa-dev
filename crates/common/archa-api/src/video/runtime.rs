use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use archa_core::JobId;
use archa_export::ExportJob;
use archa_video::encode::{Encoder, ExportIntent};
use archa_video::{VideoProject, VideoStore, VideoSummary};

use crate::{Api, Result};

/// One running export: FFmpeg plus what the progress events need.
pub(super) struct ExportSession {
    pub encoder: Encoder,
    pub total: u32,
    pub job: ExportJob,
}

/// Everything video related an [`Api`] owns.
pub struct VideoRuntime {
    pub(super) store: VideoStore,
    /// The project the agent's `video_*` tools use when they get no id (the one open in the studio).
    active: Mutex<Option<String>>,
    /// Export requests from the agent, waiting for the open studio to take them (by video id).
    intents: Mutex<HashMap<String, ExportIntent>>,
    pub(super) sessions: Mutex<HashMap<JobId, Arc<Mutex<ExportSession>>>>,
    /// Held across every load-modify-save and every save, so the agent, the studio and asset relinks never
    /// interleave and lose each other's write.
    edits: Mutex<()>,
}

impl VideoRuntime {
    /// Projects under `<data_dir>/videos`, pictures and renders under `<data_dir>/cache/video`.
    /// Without a data dir (tests) a private temp folder is used.
    pub(crate) fn open(data_dir: Option<&Path>) -> Self {
        let base = data_dir.map_or_else(
            || std::env::temp_dir().join(format!("archadev-video-{}", VideoStore::new_id())),
            Path::to_path_buf,
        );
        Self {
            store: VideoStore::new(base.join("videos"), base.join("cache").join("video")),
            active: Mutex::new(None),
            intents: Mutex::new(HashMap::new()),
            sessions: Mutex::new(HashMap::new()),
            edits: Mutex::new(()),
        }
    }

    pub(super) fn active(&self) -> Option<String> {
        self.active
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_active(&self, id: Option<String>) {
        *self.active.lock().unwrap_or_else(PoisonError::into_inner) = id;
    }

    pub(super) fn park_intent(&self, intent: ExportIntent) {
        let mut intents = self.intents.lock().unwrap_or_else(PoisonError::into_inner);
        intents.insert(intent.video_id.clone(), intent);
    }

    fn take_intent(&self, id: &str) -> Option<ExportIntent> {
        self.intents
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id)
    }
}

impl Api {
    pub fn video_list(&self) -> Result<Vec<VideoSummary>> {
        Ok(self.video.store.list()?)
    }

    pub fn video_get(&self, id: &str) -> Result<VideoProject> {
        Ok(self.video.store.load(id)?)
    }

    /// Validates and stores a project edited in the studio (sliders, aspect) or made by a tool.
    pub fn video_save(&self, project: &VideoProject) -> Result<()> {
        let _edit = self.video_edit_lock();
        Ok(self.video.store.save(project)?)
    }

    /// Loads id, lets edit change it and saves it, all under the edit lock. Nothing is saved when edit fails
    /// or leaves the project unchanged.
    pub(crate) fn video_edit<T>(
        &self,
        id: &str,
        edit: impl FnOnce(VideoProject) -> Result<(VideoProject, T)>,
    ) -> Result<(VideoProject, T)> {
        let _edit = self.video_edit_lock();
        let before = self.video.store.load(id)?;
        let (project, out) = edit(before.clone())?;
        if project != before {
            self.video.store.save(&project)?;
        }
        Ok((project, out))
    }

    pub(super) fn video_edit_lock(&self) -> MutexGuard<'_, ()> {
        self.video
            .edits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn video_remove(&self, id: &str) -> Result<()> {
        Ok(self.video.store.delete(id)?)
    }

    pub fn video_set_active(&self, id: Option<String>) {
        self.video.set_active(id);
    }

    /// The project open in the studio, if any.
    pub fn video_active(&self) -> Option<String> {
        self.video.active()
    }

    /// An export the agent asked for, once the studio is ready to render it. One-shot.
    pub fn video_take_export_intent(&self, id: &str) -> Option<ExportIntent> {
        self.video.take_intent(id)
    }

    pub(super) fn video_cache_dir(&self, id: &str) -> Result<PathBuf> {
        Ok(self.video.store.cache_dir(id)?)
    }
}
