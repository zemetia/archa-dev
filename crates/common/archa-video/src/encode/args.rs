//! Pure FFmpeg argument builder for piped image-frame encoding.

use std::ffi::OsString;

use crate::encode::audio::audio_graph;
use crate::encode::request::{ExportRequest, FrameKind, VideoFormat};

const MAX_GIF_FPS: u32 = 30;

/// Build the exact command-line arguments passed to FFmpeg for `req`.
#[must_use]
pub fn build_args(req: &ExportRequest) -> Vec<OsString> {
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
        args.extend(
            [
                "-filter_complex",
                graph.filter.as_str(),
                "-map",
                "0:v",
                "-map",
                "[aout]",
            ]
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
    args
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn as_strings(args: Vec<OsString>) -> Vec<String> {
        args.into_iter().map(|a| a.into_string().unwrap()).collect()
    }

    #[test]
    fn builds_exact_mp4_jpeg_args() {
        let got = as_strings(build_args(&req(
            VideoFormat::Mp4,
            FrameKind::Jpeg,
            30,
            "out.mp4",
        )));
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
        let got = as_strings(build_args(&req(
            VideoFormat::Mp4,
            FrameKind::Png,
            24,
            "out.mp4",
        )));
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
        let got_60 = as_strings(build_args(&req(
            VideoFormat::Gif,
            FrameKind::Png,
            60,
            "out.gif",
        )));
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

        let got_24 = as_strings(build_args(&req(
            VideoFormat::Gif,
            FrameKind::Jpeg,
            24,
            "out.gif",
        )));
        assert!(got_24.iter().any(|a| a.starts_with("fps=24,split[a][b];")));
    }

    #[test]
    fn keeps_path_with_spaces_as_single_last_arg() {
        let path = "D:/My Videos/test render 01.mp4";
        let got = as_strings(build_args(&req(
            VideoFormat::Mp4,
            FrameKind::Jpeg,
            30,
            path,
        )));
        assert_eq!(got.last().map(String::as_str), Some(path));
    }
}
