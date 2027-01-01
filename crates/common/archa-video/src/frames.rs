//! Frame-accurate stills from a video file through FFmpeg: the frames a `video` clip shows in the export
//! (`extract_frames`, one JPEG per output frame at the project fps) and a poster for the asset explorer.
//!
//! Decoding with `-ss` before `-i` and the `fps` filter is deterministic: output frame `i` is the source picture
//! at `start + i / fps`, so the preview-independent export never depends on seek timing inside a `<video>` element.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::error::{Result, VideoError};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// What to extract: `count` frames at `fps` starting `start` seconds into `source`, each at most `max_side` px.
#[derive(Clone, Copy, Debug)]
pub struct FrameJob<'a> {
    pub source: &'a Path,
    pub out_dir: &'a Path,
    pub start: f64,
    pub fps: u32,
    pub count: u32,
    pub max_side: u32,
}

/// `<out_dir>/000001.jpg` is frame 0; the number is `index + 1`.
#[must_use]
pub fn frame_file_name(index: u32) -> String {
    format!("{:06}.jpg", index + 1)
}

/// FFmpeg arguments for [`extract_frames`] (pure, so it is tested without FFmpeg).
#[must_use]
pub fn frame_args(job: &FrameJob<'_>) -> Vec<String> {
    let side = job.max_side;
    vec![
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-y".to_owned(),
        "-ss".to_owned(),
        format!("{:.3}", job.start.max(0.0)),
        "-i".to_owned(),
        job.source.display().to_string(),
        "-vf".to_owned(),
        format!(
            "fps={},scale='min({side},iw)':'min({side},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2",
            job.fps
        ),
        "-frames:v".to_owned(),
        job.count.to_string(),
        "-q:v".to_owned(),
        "3".to_owned(),
        job.out_dir.join("%06d.jpg").display().to_string(),
    ]
}

/// Writes the frames; returns how many exist (fewer than `count` when the file ends early).
pub fn extract_frames(ffmpeg: &Path, job: &FrameJob<'_>) -> Result<u32> {
    if job.count == 0 || job.fps == 0 {
        return Ok(0);
    }
    std::fs::create_dir_all(job.out_dir).map_err(|e| VideoError::io(job.out_dir, &e))?;
    run(ffmpeg, &frame_args(job))?;
    let mut n = 0;
    while job.out_dir.join(frame_file_name(n)).is_file() {
        n += 1;
    }
    Ok(n)
}

/// First picture of a video or GIF as a JPEG of at most `edge` px (asset thumbnail).
pub fn poster(ffmpeg: &Path, source: &Path, out: &Path, edge: u32) -> Result<()> {
    let args = vec![
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-y".to_owned(),
        "-i".to_owned(),
        source.display().to_string(),
        "-vf".to_owned(),
        format!("scale='min({edge},iw)':'min({edge},ih)':force_original_aspect_ratio=decrease"),
        "-frames:v".to_owned(),
        "1".to_owned(),
        "-q:v".to_owned(),
        "4".to_owned(),
        out.display().to_string(),
    ];
    run(ffmpeg, &args)?;
    if out.is_file() {
        Ok(())
    } else {
        Err(VideoError::Ffmpeg("no picture could be read".to_owned()))
    }
}

/// Length, size and sound of a media file, read from the banner `ffmpeg -i` prints (no `ffprobe` needed).
/// A sound-only file has `width` and `height` 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Probe {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    /// The file has an audio stream.
    pub has_audio: bool,
}

/// Probes `source`; `None` when FFmpeg cannot read it as a video or a sound.
pub fn probe(ffmpeg: &Path, source: &Path) -> Result<Option<Probe>> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-i"])
        .arg(source)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    // Without an output file FFmpeg exits with an error after printing the banner: only the text matters.
    let out = cmd.output().map_err(|e| VideoError::io(ffmpeg, &e))?;
    Ok(parse_probe(&String::from_utf8_lossy(&out.stderr)))
}

/// Reads `Duration: 00:00:05.04` and the first `Video: ..., 1920x1080` of an FFmpeg banner.
#[must_use]
pub fn parse_probe(banner: &str) -> Option<Probe> {
    let after = banner.split("Duration: ").nth(1)?;
    let clock = after.split(',').next()?.trim();
    let mut parts = clock.split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let s: f64 = parts.next()?.parse().ok()?;
    let has_audio = banner.contains("Audio: ");
    let (width, height) = match banner
        .split("Video: ")
        .nth(1)
        .and_then(|v| v.lines().next())
    {
        Some(video) => video.split([',', ' ']).find_map(|tok| {
            let (w, rest) = tok.split_once('x')?;
            let h: String = rest.chars().take_while(char::is_ascii_digit).collect();
            // `0x31637661` (a codec tag) is not a size.
            let (w, h) = (w.parse::<u32>().ok()?, h.parse::<u32>().ok()?);
            (w > 0 && h > 0).then_some((w, h))
        })?,
        None if has_audio => (0, 0),
        None => return None,
    };
    Some(Probe {
        duration: h * 3600.0 + m * 60.0 + s,
        width,
        height,
        has_audio,
    })
}

fn run(ffmpeg: &Path, args: &[String]) -> Result<()> {
    let mut cmd = Command::new(ffmpeg);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().map_err(|e| VideoError::io(ffmpeg, &e))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(VideoError::Ffmpeg(
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_banner_gives_duration_and_size() {
        let banner = "Input #0, mov,mp4, from 'a.mp4':\n  Duration: 00:01:05.50, start: 0.0, bitrate: 900 kb/s\n  Stream #0:0: Video: h264 (High), yuv420p(progressive), 1920x1080 [SAR 1:1 DAR 16:9], 30 fps\n";
        let p = parse_probe(banner).unwrap();
        assert!((p.duration - 65.5).abs() < 1e-9);
        assert_eq!((p.width, p.height), (1920, 1080));
        assert!(!p.has_audio);
        assert_eq!(parse_probe("nothing useful"), None);
        let song = "Duration: 00:03:10.00, start: 0.0
  Stream #0:0: Audio: mp3, 44100 Hz, stereo, fltp, 128 kb/s";
        let s = parse_probe(song).unwrap();
        assert!(s.has_audio && (s.width, s.height) == (0, 0) && (s.duration - 190.0).abs() < 1e-9);
        let with_sound = "Duration: 00:00:05.00, start: 0.0
 Stream #0:0: Video: h264, yuv420p, 640x360, 30 fps
 Stream #0:1: Audio: aac, 48000 Hz";
        assert!(parse_probe(with_sound).unwrap().has_audio);
        let tagged = "Duration: 00:00:02.00, x
 Stream #0:0: Video: h264 (High) (avc1 / 0x31637661), yuv420p, 320x180, 30 fps";
        assert_eq!(
            parse_probe(tagged).map(|p| (p.width, p.height)),
            Some((320, 180))
        );
    }

    #[test]
    fn frames_are_numbered_from_one_and_the_filter_is_fixed() {
        assert_eq!(frame_file_name(0), "000001.jpg");
        let job = FrameJob {
            source: Path::new("in.mp4"),
            out_dir: Path::new("out"),
            start: 1.5,
            fps: 30,
            count: 90,
            max_side: 1080,
        };
        let args = frame_args(&job);
        assert!(args.windows(2).any(|w| w == ["-ss", "1.500"]));
        assert!(
            args.iter()
                .any(|a| a.starts_with("fps=30,scale='min(1080,iw)'"))
        );
        assert!(args.windows(2).any(|w| w == ["-frames:v", "90"]));
    }
}
