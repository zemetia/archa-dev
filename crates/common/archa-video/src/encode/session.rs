//! Active FFmpeg subprocess session that receives frames on stdin.

use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use crate::aspect::{MAX_SIDE, MIN_SIDE};
use crate::encode::args::build_args;
use crate::encode::request::{ExportRequest, FrameKind};
use crate::error::{Result, VideoError};

const MIN_FPS: u32 = 1;
const MAX_FPS: u32 = 120;
const STDERR_LIMIT: usize = 8 * 1024;
const STDERR_CHUNK: usize = 1024;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Metadata returned when an encode finishes cleanly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodeOutput {
    pub path: PathBuf,
    pub bytes: u64,
    pub frames: u32,
}

/// Live FFmpeg encoder accepting encoded image frames one by one.
pub struct Encoder {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    stderr_buf: Arc<Mutex<Vec<u8>>>,
    stderr_thread: Option<JoinHandle<()>>,
    path: PathBuf,
    frame_kind: FrameKind,
    frames: u32,
    finished: bool,
    /// The audio filter graph FFmpeg reads (`-filter_complex_script`); removed when the encode ends.
    filter_script: Option<PathBuf>,
}

/// A fresh file in the temp folder for one export's filter graph.
fn filter_script_path() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    std::env::temp_dir().join(format!(
        "archa-ffmpeg-{}-{n}-{nanos}.txt",
        std::process::id()
    ))
}

fn remove_script(script: Option<PathBuf>) {
    if let Some(path) = script {
        let _ = std::fs::remove_file(path);
    }
}

impl Encoder {
    /// Validate `req`, ensure the output parent directory exists, and spawn FFmpeg.
    pub fn start(ffmpeg: &Path, req: &ExportRequest) -> Result<Self> {
        validate_request(req)?;

        let path = PathBuf::from(&req.path);
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| VideoError::io(parent, &e))?;
        }

        let script_path = filter_script_path();
        let plan = build_args(req, &script_path);
        let filter_script = match &plan.filter_script {
            Some(graph) => {
                std::fs::write(&script_path, graph)
                    .map_err(|e| VideoError::io(&script_path, &e))?;
                Some(script_path)
            }
            None => None,
        };

        let mut cmd = Command::new(ffmpeg);
        cmd.args(plan.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(e) => {
                remove_script(filter_script);
                return Err(VideoError::io(ffmpeg, &e));
            }
        };
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| VideoError::Ffmpeg("failed to open ffmpeg stdin pipe".to_owned()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| VideoError::Ffmpeg("failed to open ffmpeg stderr pipe".to_owned()))?;

        let stderr_buf = Arc::new(Mutex::new(Vec::new()));
        let reader_buf = Arc::clone(&stderr_buf);
        let stderr_thread = thread::spawn(move || drain_stderr(stderr, &reader_buf));

        Ok(Self {
            child: Some(child),
            stdin: Some(stdin),
            stderr_buf,
            stderr_thread: Some(stderr_thread),
            path,
            frame_kind: req.frame_kind,
            frames: 0,
            finished: false,
            filter_script,
        })
    }

    /// Write one JPEG or PNG frame to FFmpeg stdin and return the total frames pushed so far.
    pub fn push_frame(&mut self, bytes: &[u8]) -> Result<u32> {
        if !has_valid_signature(bytes, self.frame_kind) {
            return Err(VideoError::Invalid(format!(
                "frame bytes do not match expected {:?} header",
                self.frame_kind
            )));
        }

        let Some(stdin) = self.stdin.as_mut() else {
            return Err(VideoError::Ffmpeg(
                "ffmpeg stdin is already closed".to_owned(),
            ));
        };

        if let Err(err) = stdin.write_all(bytes) {
            if err.kind() == ErrorKind::BrokenPipe {
                if let Some(child) = self.child.as_mut()
                    && child.try_wait().ok().flatten().is_some()
                    && let Some(handle) = self.stderr_thread.take()
                {
                    let _ = handle.join();
                }
                return Err(VideoError::Ffmpeg(self.stderr_tail()));
            }
            return Err(VideoError::io(&self.path, &err));
        }

        self.frames += 1;
        Ok(self.frames)
    }

    /// Close stdin, wait for FFmpeg to exit, and return the output file summary.
    pub fn finish(mut self) -> Result<EncodeOutput> {
        drop(self.stdin.take());

        let Some(mut child) = self.child.take() else {
            return Err(VideoError::Ffmpeg(
                "ffmpeg process already stopped".to_owned(),
            ));
        };
        let status = child.wait().map_err(|e| VideoError::io(&self.path, &e))?;
        remove_script(self.filter_script.take());

        if let Some(handle) = self.stderr_thread.take() {
            let _ = handle.join();
        }

        if !status.success() {
            let tail = self.stderr_tail();
            let _ = std::fs::remove_file(&self.path);
            self.finished = true;
            return Err(VideoError::Ffmpeg(tail));
        }

        let bytes = std::fs::metadata(&self.path)
            .map_err(|e| VideoError::io(&self.path, &e))?
            .len();

        self.finished = true;
        Ok(EncodeOutput {
            path: self.path.clone(),
            bytes,
            frames: self.frames,
        })
    }

    /// Kill FFmpeg, wait for it to exit, and remove any partial output file.
    pub fn abort(mut self) {
        self.cleanup();
    }

    fn stderr_tail(&self) -> String {
        let buf = self
            .stderr_buf
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&buf).trim().to_owned()
    }

    fn cleanup(&mut self) {
        drop(self.stdin.take());
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(handle) = self.stderr_thread.take() {
            let _ = handle.join();
        }
        let _ = std::fs::remove_file(&self.path);
        remove_script(self.filter_script.take());
        self.finished = true;
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        if !self.finished {
            self.cleanup();
        }
    }
}

fn validate_request(req: &ExportRequest) -> Result<()> {
    if !(MIN_SIDE..=MAX_SIDE).contains(&req.width) || !req.width.is_multiple_of(2) {
        return Err(VideoError::Invalid(format!(
            "width {} must be even and in {MIN_SIDE}..={MAX_SIDE}",
            req.width
        )));
    }
    if !(MIN_SIDE..=MAX_SIDE).contains(&req.height) || !req.height.is_multiple_of(2) {
        return Err(VideoError::Invalid(format!(
            "height {} must be even and in {MIN_SIDE}..={MAX_SIDE}",
            req.height
        )));
    }
    if !(MIN_FPS..=MAX_FPS).contains(&req.fps) {
        return Err(VideoError::Invalid(format!(
            "fps {} must be in {MIN_FPS}..={MAX_FPS}",
            req.fps
        )));
    }
    if req.total_frames < 1 {
        return Err(VideoError::Invalid(
            "total_frames must be at least 1".to_owned(),
        ));
    }
    if req.path.trim().is_empty() {
        return Err(VideoError::Invalid("output path is empty".to_owned()));
    }
    let audio = crate::encode::audio_issues(&req.audio);
    if !audio.is_empty() {
        return Err(VideoError::Invalid(audio.join("; ")));
    }
    Ok(())
}

fn has_valid_signature(bytes: &[u8], kind: FrameKind) -> bool {
    match kind {
        FrameKind::Jpeg => bytes.starts_with(&[0xFF, 0xD8]),
        FrameKind::Png => bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]),
    }
}

fn drain_stderr(mut stderr: impl Read, target: &Mutex<Vec<u8>>) {
    let mut chunk = [0_u8; STDERR_CHUNK];
    while let Ok(read) = stderr.read(&mut chunk) {
        if read == 0 {
            break;
        }
        let mut buf = target.lock().unwrap_or_else(PoisonError::into_inner);
        buf.extend_from_slice(&chunk[..read]);
        if buf.len() > STDERR_LIMIT {
            let excess = buf.len() - STDERR_LIMIT;
            buf.drain(..excess);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::request::VideoFormat;

    fn valid_req() -> ExportRequest {
        ExportRequest {
            video_id: "v1".to_owned(),
            format: VideoFormat::Mp4,
            width: 320,
            height: 180,
            fps: 30,
            total_frames: 20,
            path: "out.mp4".to_owned(),
            frame_kind: FrameKind::Jpeg,
            audio: Vec::new(),
        }
    }

    #[test]
    fn validates_dimensions_fps_and_frames() {
        assert!(validate_request(&valid_req()).is_ok());

        let mut odd = valid_req();
        odd.width = 321;
        assert!(matches!(
            validate_request(&odd),
            Err(VideoError::Invalid(_))
        ));

        let mut too_small = valid_req();
        too_small.height = 62;
        assert!(matches!(
            validate_request(&too_small),
            Err(VideoError::Invalid(_))
        ));

        let mut too_large = valid_req();
        too_large.width = 4098;
        assert!(matches!(
            validate_request(&too_large),
            Err(VideoError::Invalid(_))
        ));

        let mut bad_fps = valid_req();
        bad_fps.fps = 121;
        assert!(matches!(
            validate_request(&bad_fps),
            Err(VideoError::Invalid(_))
        ));

        let mut zero_frames = valid_req();
        zero_frames.total_frames = 0;
        assert!(matches!(
            validate_request(&zero_frames),
            Err(VideoError::Invalid(_))
        ));
    }

    #[test]
    fn validates_frame_signatures() {
        assert!(has_valid_signature(&[0xFF, 0xD8, 0xFF], FrameKind::Jpeg));
        assert!(!has_valid_signature(
            &[0x89, 0x50, 0x4E, 0x47],
            FrameKind::Jpeg
        ));
        assert!(has_valid_signature(
            &[0x89, 0x50, 0x4E, 0x47, 0x0D],
            FrameKind::Png
        ));
        assert!(!has_valid_signature(&[0xFF, 0xD8, 0xFF], FrameKind::Png));
    }

    #[test]
    fn drain_stderr_keeps_bounded_tail() {
        let input = vec![b'x'; STDERR_LIMIT + 500];
        let mut expected = input[500..].to_vec();
        expected[STDERR_LIMIT - 1] = b'z';
        let mut data = input;
        let last = data.len() - 1;
        data[last] = b'z';

        let buf = Mutex::new(Vec::new());
        drain_stderr(std::io::Cursor::new(data), &buf);

        let result = buf.into_inner().unwrap();
        assert_eq!(result.len(), STDERR_LIMIT);
        assert_eq!(result, expected);
    }
}
