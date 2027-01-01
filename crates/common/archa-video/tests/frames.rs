//! Frame extraction against a real FFmpeg (skipped when none is installed, like the encoder test).

use std::process::Command;

use archa_video::encode::locate_ffmpeg;
use archa_video::frames::{FrameJob, extract_frames, frame_file_name, poster, probe};

#[test]
fn frames_poster_and_probe_of_a_generated_clip() {
    let tmp = tempfile::tempdir().unwrap();
    let Ok(ffmpeg) = locate_ffmpeg(&tmp.path().join("plugins")) else {
        eprintln!("ffmpeg not installed: skipped");
        return;
    };
    let clip = tmp.path().join("clip.mp4");
    let made = Command::new(&ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg("testsrc=size=320x180:rate=30:duration=2")
        .args(["-pix_fmt", "yuv420p"])
        .arg(&clip)
        .status()
        .unwrap();
    assert!(made.success());

    let info = probe(&ffmpeg, &clip).unwrap().expect("a video");
    assert!((info.duration - 2.0).abs() < 0.1);
    assert_eq!((info.width, info.height), (320, 180));

    let out = tmp.path().join("frames");
    let n = extract_frames(
        &ffmpeg,
        &FrameJob {
            source: &clip,
            out_dir: &out,
            start: 0.5,
            fps: 10,
            count: 8,
            max_side: 160,
        },
    )
    .unwrap();
    assert_eq!(n, 8);
    assert!(out.join(frame_file_name(7)).is_file());
    let first = image::open(out.join(frame_file_name(0))).unwrap();
    assert_eq!((first.width(), first.height()), (160, 90));

    let thumb = tmp.path().join("poster.jpg");
    poster(&ffmpeg, &clip, &thumb, 64).unwrap();
    assert!(image::open(&thumb).unwrap().width() <= 64);
}
