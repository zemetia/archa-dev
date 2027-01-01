//! Frame-by-frame export: begin (FFmpeg starts), frame (pushed in order), finish (file written) or abort.
//! The webview renders each frame at time `n / fps`; Rust owns the file, the job id and cancellation.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use archa_core::JobId;
use archa_export::{ExportOutcome, ExportPhase, ExportProgress};
use archa_video::encode::{Encoder, ExportRequest, locate_ffmpeg};

use super::runtime::ExportSession;
use crate::{Api, ApiError, Result};

impl Api {
    /// Starts FFmpeg for `request` and returns the job id the frames, cancel and progress events use.
    pub fn video_export_begin(&self, request: &ExportRequest) -> Result<JobId> {
        let ffmpeg = locate_ffmpeg(&self.plugins_dir()?)?;
        let request = &self.with_audio_files(&ffmpeg, request)?;
        let id = JobId::new();
        let job = self.start_job(&id)?;
        let encoder = match Encoder::start(&ffmpeg, request) {
            Ok(encoder) => encoder,
            Err(e) => {
                self.end_job(&id);
                return Err(e.into());
            }
        };
        self.video
            .sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                id.clone(),
                Arc::new(Mutex::new(ExportSession {
                    encoder,
                    total: request.total_frames,
                    job,
                })),
            );
        Ok(id)
    }

    /// The request with every sound's library path swapped for the real file; sounds of files without an audio stream
    /// (a video recorded without sound) are left out, so the mix never fails on them.
    fn with_audio_files(&self, ffmpeg: &Path, request: &ExportRequest) -> Result<ExportRequest> {
        let mut request = request.clone();
        let mut segments = Vec::with_capacity(request.audio.len());
        for mut segment in request.audio {
            let file = self.asset_abs_path(&segment.path)?;
            let has_audio = archa_video::frames::probe(ffmpeg, &file)?.is_some_and(|p| p.has_audio);
            if has_audio {
                segment.path = file.display().to_string();
                segments.push(segment);
            }
        }
        request.audio = segments;
        Ok(request)
    }

    /// Pushes the next frame. After `cancel_export` the session is torn down and this answers `Cancelled`.
    pub fn video_export_frame(
        &self,
        job: &JobId,
        bytes: &[u8],
        on_progress: &mut dyn FnMut(ExportProgress),
    ) -> Result<()> {
        let session = self.session(job)?;
        let mut session = session.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(e) = session.job.check() {
            drop(session);
            self.video_export_abort(job);
            return Err(e.into());
        }
        let done = match session.encoder.push_frame(bytes) {
            Ok(done) => done,
            Err(e) => {
                drop(session);
                self.video_export_abort(job);
                return Err(e.into());
            }
        };
        on_progress(ExportProgress::new(
            job,
            ExportPhase::Frames,
            done,
            session.total,
        ));
        Ok(())
    }

    /// Closes the encoder and reports the written file.
    pub fn video_export_finish(
        &self,
        job: &JobId,
        on_progress: &mut dyn FnMut(ExportProgress),
    ) -> Result<ExportOutcome> {
        let session = self.take_session(job)?;
        let session = Arc::into_inner(session)
            .ok_or_else(|| ApiError::Unsupported("export session is still in use".to_owned()))?
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        on_progress(ExportProgress::new(
            job,
            ExportPhase::Encode,
            session.total,
            session.total,
        ));
        let total = session.total;
        let result = session.encoder.finish();
        self.end_job(job);
        let out = result?;
        self.asset_register_export(&out.path);
        let warnings = if out.frames < total {
            vec![format!(
                "only {} of {total} frames were rendered",
                out.frames
            )]
        } else {
            Vec::new()
        };
        Ok(ExportOutcome {
            path: out.path.display().to_string(),
            bytes: out.bytes,
            warnings,
        })
    }

    /// Stops FFmpeg and deletes the partial file. Safe to call for a job that is already gone.
    pub fn video_export_abort(&self, job: &JobId) {
        if let Ok(session) = self.take_session(job)
            && let Some(session) = Arc::into_inner(session)
        {
            session
                .into_inner()
                .unwrap_or_else(PoisonError::into_inner)
                .encoder
                .abort();
        }
        self.end_job(job);
    }

    fn session(&self, job: &JobId) -> Result<Arc<Mutex<ExportSession>>> {
        let sessions = self
            .video
            .sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        sessions
            .get(job)
            .cloned()
            .ok_or_else(|| ApiError::NotFound(format!("video export {}", job.as_str())))
    }

    fn take_session(&self, job: &JobId) -> Result<Arc<Mutex<ExportSession>>> {
        let mut sessions = self
            .video
            .sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        sessions
            .remove(job)
            .ok_or_else(|| ApiError::NotFound(format!("video export {}", job.as_str())))
    }
}
