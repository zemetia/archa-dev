//! Pure FFmpeg argument builder for piped image-frame encoding.

use std::ffi::OsString;
use std::path::Path;

use crate::encode::audio::audio_graph;
use crate::encode::request::{ExportRequest, FrameKind, VideoFormat};

const MAX_GIF_FPS: u32 = 30;

/// What FFmpeg is started with: its arguments, plus the audio filter graph to write to the file the arguments
/// name (`-filter_complex_script`). A long timeline with fades makes a graph far longer than a Windows command
/// line may be (32 767 characters), so it never goes on the command line itself.
#[derive(Clone, Debug, PartialEq)]
pub struct FfmpegPlan {
    pub args: Vec<OsString>,
    /// Contents for `filter_script`; `None` when the export has no audio graph (and no file is needed).
    pub filter_script: Option<String>,
}

/// Build the exact command-line arguments passed to FFmpeg for `req`; an audio graph is read from
/// `filter_script` (the caller writes [`FfmpegPlan::filter_script`] there before starting FFmpeg).
#[must_use]
pub fn build_args(req: &ExportRequest, filter_script: &Path) -> FfmpegPlan {
    let codec = match req.frame_kind {
        FrameKind::Jpeg => "mjpeg",
        FrameKind::Png => "png",
    };

    let mut args: Vec<OsString> = [
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-progress",
        "pipe:2",
        "-nostats",
        "-f",
        "image2pipe",
        "-framerate",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();

    args.push(OsString::from(req.fps.to_string()));
    args.push(OsString::from("-c:v"));
    args.push(OsString::from(codec));
    args.push(OsString::from("-i"));
    args.push(OsString::from("-"));

    let graph = match req.format {
        VideoFormat::Mp4 => {
            audio_graph(&req.audio, f64::from(req.total_frames) / f64::from(req.fps))
        }
        VideoFormat::Gif => None,
    };
    if let Some(graph) = &graph {
        for input in &graph.inputs {
            args.push(OsString::from("-i"));
            args.push(OsString::from(input));
        }
        args.push(OsString::from("-filter_complex_script"));
        args.push(filter_script.as_os_str().to_owned());
        args.extend(
            ["-map", "0:v", "-map", "[aout]"]
                .into_iter()
                .map(OsString::from),
        );
    }

    match req.format {
        VideoFormat::Mp4 => {
            args.extend(
                [
                    "-c:v",
                    "libx264",
                    "-preset",
                    "veryfast",
                    "-crf",
                    "18",
                    "-pix_fmt",
                    "yuv420p",
                    "-movflags",
                    "+faststart",
                ]
                .into_iter()
                .map(OsString::from),
            );
            if graph.is_some() {
                args.extend(
                    ["-c:a", "aac", "-b:a", "192k", "-ar", "48000", "-ac", "2"]
                        .into_iter()
                        .map(OsString::from),
                );
            } else {
                args.push(OsString::from("-an"));
            }
        }
        VideoFormat::Gif => {
            let gif_fps = req.fps.min(MAX_GIF_FPS);
            let filter = format!(
                "fps={gif_fps},split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5"
            );
            args.push(OsString::from("-vf"));
            args.push(OsString::from(filter));
            args.push(OsString::from("-loop"));
            args.push(OsString::from("0"));
        }
    }

    args.push(OsString::from(&req.path));
    FfmpegPlan {
        args,
        filter_script: graph.map(|g| g.filter),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::audio::{AudioSegment, MAX_GAIN_POINTS, MAX_SEGMENTS};

    fn req(format: VideoFormat, frame_kind: FrameKind, fps: u32, path: &str) -> ExportRequest {
        ExportRequest {
            video_id: "vid-1".to_owned(),
            format,
            width: 320,
            height: 180,
            fps,
            total_frames: 20,
            path: path.to_owned(),
            frame_kind,
            audio: Vec::new(),
        }
    }

    fn as_strings(plan: FfmpegPlan) -> Vec<String> {
        plan.args
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect()
    }

    fn script() -> &'static Path {
        Path::new("graph.txt")
    }

    #[test]
    fn builds_exact_mp4_jpeg_args() {
        let got = as_strings(build_args(
            &req(VideoFormat::Mp4, FrameKind::Jpeg, 30, "out.mp4"),
            script(),
        ));
        assert_eq!(
            got,
            vec![
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-progress",
                "pipe:2",
                "-nostats",
                "-f",
                "image2pipe",
                "-framerate",
                "30",
                "-c:v",
                "mjpeg",
                "-i",
                "-",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "18",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
                "-an",
                "out.mp4",
            ]
        );
    }

    #[test]
    fn builds_exact_mp4_png_args() {
        let got = as_strings(build_args(
            &req(VideoFormat::Mp4, FrameKind::Png, 24, "out.mp4"),
            script(),
        ));
        assert_eq!(
            got,
            vec![
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-progress",
                "pipe:2",
                "-nostats",
                "-f",
                "image2pipe",
                "-framerate",
                "24",
                "-c:v",
                "png",
                "-i",
                "-",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "18",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
                "-an",
                "out.mp4",
            ]
        );
    }

    #[test]
    fn builds_exact_gif_args_and_caps_fps_at_30() {
        let got_60 = as_strings(build_args(
            &req(VideoFormat::Gif, FrameKind::Png, 60, "out.gif"),
            script(),
        ));
        assert_eq!(
            got_60,
            vec![
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-progress",
                "pipe:2",
                "-nostats",
                "-f",
                "image2pipe",
                "-framerate",
                "60",
                "-c:v",
                "png",
                "-i",
                "-",
                "-vf",
                "fps=30,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=5",
                "-loop",
                "0",
                "out.gif",
            ]
        );

        let got_24 = as_strings(build_args(
            &req(VideoFormat::Gif, FrameKind::Jpeg, 24, "out.gif"),
            script(),
        ));
        assert!(got_24.iter().any(|a| a.starts_with("fps=24,split[a][b];")));
    }

    #[test]
    fn keeps_path_with_spaces_as_single_last_arg() {
        let path = "D:/My Videos/test render 01.mp4";
        let got = as_strings(build_args(
            &req(VideoFormat::Mp4, FrameKind::Jpeg, 30, path),
            script(),
        ));
        assert_eq!(got.last().map(String::as_str), Some(path));
    }

    fn faded_sound(i: usize) -> AudioSegment {
        let gain = (0..MAX_GAIN_POINTS)
            .map(|p| {
                #[allow(clippy::cast_precision_loss)]
                let t = p as f64 * 0.1;
                [t, if p % 2 == 0 { 0.25 } else { 1.75 }]
            })
            .collect();
        AudioSegment {
            path: format!("C:/Music/track {i}.mp3"),
            #[allow(clippy::cast_precision_loss)]
            start: i as f64 * 7.0,
            duration: 7.0,
            trim_in: 0.0,
            gain,
        }
    }

    #[test]
    fn a_long_timeline_keeps_its_audio_graph_off_the_command_line() {
        let mut long = req(VideoFormat::Mp4, FrameKind::Jpeg, 30, "out.mp4");
        long.total_frames = 30 * 7 * 32;
        long.audio = (0..MAX_SEGMENTS).map(faded_sound).collect();

        let plan = build_args(&long, script());

        let graph = plan.filter_script.clone().expect("an audio graph");
        assert!(
            graph.len() > 32_767,
            "the graph ({} chars) is longer than a Windows command line",
            graph.len()
        );
        let args = as_strings(plan);
        let i = args
            .iter()
            .position(|a| a == "-filter_complex_script")
            .expect("graph passed as a file");
        assert_eq!(args[i + 1], "graph.txt");
        assert!(!args.iter().any(|a| a == "-filter_complex"));
        assert!(
            !args.iter().any(|a| a.contains("amix")),
            "the graph itself is not an argument"
        );
        let command_line: usize = args.iter().map(|a| a.len() + 3).sum();
        assert!(command_line < 8_000, "command line is {command_line} chars");
    }

    #[test]
    fn no_audio_needs_no_script() {
        let plan = build_args(
            &req(VideoFormat::Mp4, FrameKind::Jpeg, 30, "out.mp4"),
            script(),
        );
        assert!(plan.filter_script.is_none());
        assert!(
            !as_strings(plan)
                .iter()
                .any(|a| a == "-filter_complex_script")
        );
    }
}
