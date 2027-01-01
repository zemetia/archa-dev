//! Optimistic concurrency for the studio: every load hands out a revision, and a studio save names the
//! revision it started from. A save over a project the agent changed in between is refused, so the studio
//! can merge instead of writing its older copy over the agent's edit.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use archa_video::VideoProject;

use crate::{Api, ApiError, Result};

/// A project plus the revision it was read at.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct VideoSnapshot {
    pub project: VideoProject,
    /// Opaque token; changes whenever the stored project changes. Never persisted.
    pub revision: String,
}

/// Content hash of a project as the store hands it out (so it needs no field in the file).
#[must_use]
pub fn revision_of(project: &VideoProject) -> String {
    let bytes = serde_json::to_vec(project).unwrap_or_default();
    let digest = Sha256::digest(&bytes);
    digest[..12]
        .iter()
        .fold(String::with_capacity(24), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        })
}

impl Api {
    /// The project and its current revision (what the studio opens and reloads).
    pub fn video_snapshot(&self, id: &str) -> Result<VideoSnapshot> {
        let project = self.video.store.load(id)?;
        Ok(VideoSnapshot {
            revision: revision_of(&project),
            project,
        })
    }

    /// Saves a studio edit only if the stored project is still at `base_revision`, and returns the new
    /// revision. Refused with [`ApiError::Conflict`] when someone (the agent, a relink) saved in between.
    pub fn video_save_if(&self, project: &VideoProject, base_revision: &str) -> Result<String> {
        let _edit = self.video_edit_lock();
        let current = self.video.store.load(&project.spec.id)?;
        if revision_of(&current) != base_revision {
            return Err(ApiError::Conflict(format!(
                "video project {} changed since it was opened",
                project.spec.id
            )));
        }
        self.video.store.save(project)?;
        // The revision of what a later load returns (the store may normalise what it writes).
        Ok(revision_of(&self.video.store.load(&project.spec.id)?))
    }
}
