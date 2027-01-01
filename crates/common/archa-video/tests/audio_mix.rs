//! The audio mix of an MP4 export, against a real FFmpeg (skipped when it is not installed): stream count, durations,
//! and that the gain curve really shapes the sound (ADR-0012).

use std::path::{Path, PathBuf};
use std::process::Command;

use archa_video::encode::{
    AudioSegment, Encoder, ExportRequest, FrameKind, VideoFormat, locate_ffmpeg,
};
use image::codecs::jpeg::JpegEncoder;
use image::{ColorType, ImageEncoder, Rgb, RgbImage};

const FPS: u32 = 30;
const FRAMES: u32 = 90; // 3 seconds

fn frame() -> Vec<u8> {
    let img = RgbImage::from_pixel(160, 90, Rgb([30, 60, 120]));
    let mut out = Vec::new();
    JpegEncoder::new(&mut out)
        .write_image(img.as_raw(), 160, 90, ColorType::Rgb8.into())
        .expect("jpeg");
    out
}

fn tone(ffmpeg: &Path, dir: &Path, name: &str, hz: u32, seconds: u32) -> String {
    let path = dir.join(name);
    let status = Command::new(ffmpeg)
        .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
        .arg(format!("sine=frequency={hz}:duration={seconds}"))
        .arg(&path)
        .status()
        .expect("run ffmpeg");
    assert!(status.success());
    path.to_string_lossy().into_owned()
}

fn export(ffmpeg: &Path, out: &Path, audio: Vec<AudioSegment>) {
    let req = ExportRequest {
        video_id: "v".to_owned(),
        format: VideoFormat::Mp4,
        width: 160,
        height: 90,
        fps: FPS,
        total_frames: FRAMES,
        path: out.to_string_lossy().into_owned(),
        frame_kind: FrameKind::Jpeg,
        audio,
    };
    let mut enc = Encoder::start(ffmpeg, &req).expect("start");
    for _ in 0..FRAMES {
        enc.push_frame(&frame()).expect("push");
    }
    enc.finish().expect("finish");
}

fn ffprobe(ffmpeg: &Path) -> PathBuf {
    ffmpeg.with_file_name(if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    })
}

fn streams(ffmpeg: &Path, file: &Path) -> serde_json::Value {
    let out = Command::new(ffprobe(ffmpeg))
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name,duration",
            "-of",
            "json",
        ])
        .arg(file)
        .output()
        .expect("ffprobe");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("json")
}

/// Mean level (dB) of `[from, from + len)` seconds of the audio track.
fn mean_db(ffmpeg: &Path, file: &Path, from: f64, len: f64) -> f64 {
    let out = Command::new(ffmpeg)
        .args([
            "-v",
            "info",
            "-ss",
            &from.to_string(),
            "-t",
            &len.to_string(),
            "-i",
        ])
        .arg(file)
        .args(["-vn", "-af", "volumedetect", "-f", "null", "-"])
        .output()
        .expect("ffmpeg");
    let text = String::from_utf8_lossy(&out.stderr).into_owned();
    let line = text
        .lines()
        .find(|l| l.contains("mean_volume"))
        .expect("mean_volume line");
    line.split("mean_volume:")
        .nth(1)
        .and_then(|v| v.trim().split(' ').next())
        .and_then(|v| v.parse().ok())
        .expect("number")
}

#[test]
fn mixes_sounds_into_one_aac_track_of_the_video_length() {
    let Ok(ffmpeg) = locate_ffmpeg(Path::new("__none__")) else {
        eprintln!("skipping audio mix test: ffmpeg not found");
        return;
    };
    if !ffprobe(&ffmpeg).is_file() {
        eprintln!("skipping audio mix test: ffprobe not found");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let a = tone(&ffmpeg, dir.path(), "a.wav", 440, 5);
    let b = tone(&ffmpeg, dir.path(), "b.wav", 880, 5);
    let out = dir.path().join("mixed.mp4");
    export(
        &ffmpeg,
        &out,
        vec![
            AudioSegment {
                path: a,
                start: 0.0,
                duration: 3.0,
                trim_in: 1.0,
                gain: vec![[0.0, 0.5], [3.0, 0.5]],
            },
            AudioSegment {
                path: b,
                start: 1.0,
                duration: 1.0,
                trim_in: 0.0,
                gain: vec![[0.0, 0.0], [0.5, 1.0], [1.0, 0.0]],
            },
        ],
    );
    let info = streams(&ffmpeg, &out);
    let list = info["streams"].as_array().expect("streams");
    let kinds: Vec<&str> = list
        .iter()
        .map(|s| s["codec_type"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(kinds.iter().filter(|k| **k == "video").count(), 1, "{info}");
    assert_eq!(kinds.iter().filter(|k| **k == "audio").count(), 1, "{info}");
    let audio = list
        .iter()
        .find(|s| s["codec_type"] == "audio")
        .expect("audio");
    assert_eq!(audio["codec_name"], "aac");
    let seconds: f64 = audio["duration"]
        .as_str()
        .expect("duration")
        .parse()
        .expect("f64");
    assert!((seconds - 3.0).abs() < 0.15, "audio duration {seconds}");
}

#[test]
fn the_gain_curve_shapes_the_sound_and_no_audio_means_no_audio_stream() {
    let Ok(ffmpeg) = locate_ffmpeg(Path::new("__none__")) else {
        eprintln!("skipping audio mix test: ffmpeg not found");
        return;
    };
    if !ffprobe(&ffmpeg).is_file() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let a = tone(&ffmpeg, dir.path(), "a.wav", 440, 5);
    let out = dir.path().join("fade.mp4");
    // Fade in over the first second, silence after 2 s.
    export(
        &ffmpeg,
        &out,
        vec![AudioSegment {
            path: a,
            start: 0.0,
            duration: 2.0,
            trim_in: 0.0,
            gain: vec![[0.0, 0.0], [1.0, 1.0], [2.0, 1.0]],
        }],
    );
    let start = mean_db(&ffmpeg, &out, 0.0, 0.2);
    let loud = mean_db(&ffmpeg, &out, 1.2, 0.5);
    assert!(
        loud - start > 10.0,
        "fade-in: start {start} dB, later {loud} dB"
    );
    let after = mean_db(&ffmpeg, &out, 2.3, 0.5);
    assert!(loud - after > 30.0, "silence after the clip: {after} dB");

    let silent = dir.path().join("silent.mp4");
    export(&ffmpeg, &silent, Vec::new());
    let info = streams(&ffmpeg, &silent);
    assert!(
        info["streams"]
            .as_array()
            .expect("streams")
            .iter()
            .all(|s| s["codec_type"] != "audio")
    );
}

/// The longest mix the studio can ask for (every sound with a full gain curve) makes a filter graph far over the
/// Windows command line limit; it reaches FFmpeg as a file, so the export still works.
#[test]
fn the_biggest_allowed_mix_still_encodes() {
    use archa_video::encode::{MAX_GAIN_POINTS, MAX_SEGMENTS};
    let Ok(ffmpeg) = locate_ffmpeg(Path::new("__none__")) else {
        eprintln!("skipping audio mix test: ffmpeg not found");
        return;
    };
    if !ffprobe(&ffmpeg).is_file() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let a = tone(&ffmpeg, dir.path(), "a.wav", 440, 4);
    let audio: Vec<AudioSegment> = (0..MAX_SEGMENTS)
        .map(|i| AudioSegment {
            path: a.clone(),
            #[allow(clippy::cast_precision_loss)]
            start: (i % 3) as f64 * 0.5,
            duration: 1.5,
            trim_in: 0.0,
            gain: (0..MAX_GAIN_POINTS)
                .map(|p| {
                    #[allow(clippy::cast_precision_loss)]
                    let t = p as f64 * 1.5 / MAX_GAIN_POINTS as f64;
                    [t, if p % 2 == 0 { 0.1 } else { 0.6 }]
                })
                .collect(),
        })
        .collect();
    let out = dir.path().join("big mix.mp4");
    export(&ffmpeg, &out, audio);
    let info = streams(&ffmpeg, &out);
    let list = info["streams"].as_array().expect("streams");
    assert!(list.iter().any(|s| s["codec_type"] == "audio"), "{info}");
}
