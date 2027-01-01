use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;

use archa_video::VideoError;
use archa_video::encode::{Encoder, ExportRequest, FrameKind, VideoFormat, locate_ffmpeg};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder, Rgb, RgbImage};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;
const FRAMES: u32 = 20;
const FPS: u32 = 20;

fn solid_frame(index: u32, kind: FrameKind) -> Vec<u8> {
    let r = u8::try_from((index * 12) % 256).unwrap_or(0);
    let g = u8::try_from((index * 7 + 80) % 256).unwrap_or(0);
    let b = u8::try_from((index * 3 + 160) % 256).unwrap_or(0);
    let img = RgbImage::from_pixel(WIDTH, HEIGHT, Rgb([r, g, b]));
    let mut out = Vec::new();
    match kind {
        FrameKind::Jpeg => {
            JpegEncoder::new(&mut out)
                .encode(img.as_raw(), WIDTH, HEIGHT, ColorType::Rgb8.into())
                .expect("encode jpeg");
        }
        FrameKind::Png => {
            PngEncoder::new(Cursor::new(&mut out))
                .write_image(img.as_raw(), WIDTH, HEIGHT, ColorType::Rgb8.into())
                .expect("encode png");
        }
    }
    out
}

fn find_ffprobe() -> Option<PathBuf> {
    let bin = if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    };
    let path_var = std::env::var("PATH").unwrap_or_default();
    std::env::split_paths(&path_var)
        .map(|d| d.join(bin))
        .find(|p| p.is_file())
}

fn req(format: VideoFormat, frame_kind: FrameKind, path: &Path) -> ExportRequest {
    ExportRequest {
        video_id: "test-video".to_owned(),
        format,
        width: WIDTH,
        height: HEIGHT,
        fps: FPS,
        total_frames: FRAMES,
        path: path.to_string_lossy().into_owned(),
        frame_kind,
        audio: Vec::new(),
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn encodes_mp4_and_gif_and_handles_bad_input_and_abort() {
    let Ok(ffmpeg) = locate_ffmpeg(Path::new("__no_plugins_dir__")) else {
        eprintln!("skipping encode integration test: ffmpeg not found on PATH");
        return;
    };

    let dir = tempfile::tempdir().expect("tempdir");

    // 1) MP4 from JPEG frames
    let mp4_path = dir.path().join("nested").join("sample output.mp4");
    let mut enc = Encoder::start(&ffmpeg, &req(VideoFormat::Mp4, FrameKind::Jpeg, &mp4_path))
        .expect("start mp4");
    let mut pushed = 0;
    for i in 0..FRAMES {
        pushed = enc
            .push_frame(&solid_frame(i, FrameKind::Jpeg))
            .expect("push jpeg");
    }
    assert_eq!(pushed, FRAMES);
    let mp4_out = enc.finish().expect("finish mp4");
    assert_eq!(mp4_out.frames, FRAMES);
    assert!(mp4_out.path.is_file());
    assert!(mp4_out.bytes > 0);
    let mp4_bytes = std::fs::read(&mp4_out.path).expect("read mp4");
    assert!(mp4_bytes.len() > 8);
    assert_eq!(&mp4_bytes[4..8], b"ftyp");

    if let Some(ffprobe) = find_ffprobe() {
        let output = Command::new(ffprobe)
            .args([
                "-v",
                "error",
                "-count_frames",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=nb_read_frames,width,height,duration",
                "-of",
                "json",
            ])
            .arg(&mp4_out.path)
            .output()
            .expect("run ffprobe");
        assert!(
            output.status.success(),
            "ffprobe failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let json: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("parse ffprobe json");
        let stream = &json["streams"][0];
        let nb_read_frames: u32 = stream["nb_read_frames"]
            .as_str()
            .expect("nb_read_frames string")
            .parse()
            .expect("nb_read_frames number");
        assert_eq!(nb_read_frames, FRAMES);
        assert_eq!(stream["width"].as_u64(), Some(u64::from(WIDTH)));
        assert_eq!(stream["height"].as_u64(), Some(u64::from(HEIGHT)));
        let duration: f64 = stream["duration"]
            .as_str()
            .expect("duration string")
            .parse()
            .expect("duration float");
        let expected_duration = f64::from(FRAMES) / f64::from(FPS);
        assert!(
            (duration - expected_duration).abs() < 0.2,
            "expected duration ~{expected_duration}, got {duration}"
        );
    } else {
        eprintln!("skipping ffprobe checks: ffprobe not found on PATH");
    }

    // 2) GIF from PNG frames
    let gif_path = dir.path().join("sample.gif");
    let mut enc = Encoder::start(&ffmpeg, &req(VideoFormat::Gif, FrameKind::Png, &gif_path))
        .expect("start gif");
    for i in 0..FRAMES {
        pushed = enc
            .push_frame(&solid_frame(i, FrameKind::Png))
            .expect("push png");
    }
    assert_eq!(pushed, FRAMES);
    let gif_out = enc.finish().expect("finish gif");
    assert_eq!(gif_out.frames, FRAMES);
    assert!(gif_out.path.is_file());
    assert!(gif_out.bytes > 0);
    let gif_bytes = std::fs::read(&gif_out.path).expect("read gif");
    assert!(gif_bytes.starts_with(b"GIF89a"));

    // 3) Bad first byte rejected
    let bad_path = dir.path().join("bad.mp4");
    let mut enc = Encoder::start(&ffmpeg, &req(VideoFormat::Mp4, FrameKind::Jpeg, &bad_path))
        .expect("start bad");
    let err = enc.push_frame(&[0x00, 0x01, 0x02, 0x03]).unwrap_err();
    assert!(matches!(err, VideoError::Invalid(_)));
    enc.abort();
    assert!(!bad_path.exists());

    // 4) Abort leaves no output file
    let abort_path = dir.path().join("aborted.mp4");
    let mut enc = Encoder::start(
        &ffmpeg,
        &req(VideoFormat::Mp4, FrameKind::Jpeg, &abort_path),
    )
    .expect("start abort");
    enc.push_frame(&solid_frame(0, FrameKind::Jpeg))
        .expect("push 0");
    enc.push_frame(&solid_frame(1, FrameKind::Jpeg))
        .expect("push 1");
    enc.abort();
    assert!(!abort_path.exists());
}
