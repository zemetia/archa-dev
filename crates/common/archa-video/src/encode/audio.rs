//! The audio of an MP4 export (ADR-0012): every audible clip becomes one FFmpeg input, is cut (`atrim`), shaped by its
//! gain curve (`volume` as a function of clip time), placed on the timeline (`adelay`) and mixed with the others
//! (`amix`), then padded or cut to the exact video length. The curve is sampled by the studio (one evaluator for
//! keyframes and fades, see `engine/audio` in the UI); Rust only turns the samples into a filter graph.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

/// Sample rate of the mix.
const SAMPLE_RATE: u32 = 48_000;
/// At most this many points per clip keep the filter graph a sane size (it goes to FFmpeg as a file).
pub const MAX_GAIN_POINTS: usize = 64;
/// Most sounds one export mixes.
pub const MAX_SEGMENTS: usize = 32;

/// One sound on the timeline. `path` is a library path from the studio; the API layer swaps it for an absolute file path
/// before the encoder starts, and drops files that have no audio stream.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AudioSegment {
    pub path: String,
    /// Seconds from the start of the video.
    pub start: f64,
    /// Seconds on the timeline.
    pub duration: f64,
    /// Where inside the file the sound starts, in seconds.
    pub trim_in: f64,
    /// Gain samples `[clipTime, gain]`, sorted by time, piecewise linear; gain 0..=2. At least one point.
    pub gain: Vec<[f64; 2]>,
}

/// FFmpeg pieces for the audio of one export.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioGraph {
    /// File paths, one `-i` each (input 1 is the first; input 0 is the frame pipe).
    pub inputs: Vec<String>,
    /// The `-filter_complex` graph; its output pad is `[aout]`.
    pub filter: String,
}

/// Builds the graph, or `None` when there is nothing to hear.
#[must_use]
pub fn audio_graph(segments: &[AudioSegment], total_seconds: f64) -> Option<AudioGraph> {
    if segments.is_empty() || total_seconds <= 0.0 {
        return None;
    }
    let mut filter = String::new();
    let mut labels = String::new();
    for (i, seg) in segments.iter().enumerate() {
        let input = i + 1;
        let delay_ms = (seg.start.max(0.0) * 1000.0).round();
        let _ = write!(
            filter,
            "[{input}:a]atrim=start={}:duration={},asetpts=PTS-STARTPTS,\
             aformat=sample_fmts=fltp:sample_rates={SAMPLE_RATE}:channel_layouts=stereo,{},\
             adelay={delay_ms}:all=1[a{i}];",
            num(seg.trim_in.max(0.0)),
            num(seg.duration),
            volume_filter(&seg.gain),
        );
        let _ = write!(labels, "[a{i}]");
    }
    let _ = write!(
        filter,
        "{labels}amix=inputs={}:duration=longest:normalize=0,\
         alimiter=limit=0.95,apad=whole_dur={},atrim=end={}[aout]",
        segments.len(),
        num(total_seconds),
        num(total_seconds),
    );
    Some(AudioGraph {
        inputs: segments.iter().map(|s| s.path.clone()).collect(),
        filter,
    })
}

/// `volume=<g>` for a flat curve, else a `between`-free partition of the time line into linear pieces.
fn volume_filter(gain: &[[f64; 2]]) -> String {
    let Some(first) = gain.first() else {
        return "volume=1".to_owned();
    };
    if gain.iter().all(|p| (p[1] - first[1]).abs() < 1e-4) {
        return format!("volume={}", num(first[1]));
    }
    let mut expr = format!("lt(t,{})*{}", num(first[0]), num(first[1]));
    for pair in gain.windows(2) {
        let (t0, g0, t1, g1) = (pair[0][0], pair[0][1], pair[1][0], pair[1][1]);
        let span = (t1 - t0).max(1e-4);
        let _ = write!(
            expr,
            "+gte(t,{})*lt(t,{})*({}+({})*(t-{})/{})",
            num(t0),
            num(t1),
            num(g0),
            num(g1 - g0),
            num(t0),
            num(span),
        );
    }
    if let Some(last) = gain.last() {
        let _ = write!(expr, "+gte(t,{})*{}", num(last[0]), num(last[1]));
    }
    format!("volume='{expr}':eval=frame")
}

/// A number without trailing zeros (`1.5`, `0`, `2`).
fn num(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

/// Problems with the segments of a request, as sentences.
#[must_use]
pub fn audio_issues(segments: &[AudioSegment]) -> Vec<String> {
    let mut issues = Vec::new();
    if segments.len() > MAX_SEGMENTS {
        issues.push(format!(
            "at most {MAX_SEGMENTS} sounds can be mixed, got {}",
            segments.len()
        ));
    }
    for (i, s) in segments.iter().enumerate() {
        let ok = [s.start, s.duration, s.trim_in]
            .iter()
            .all(|n| n.is_finite())
            && s.start >= 0.0
            && s.trim_in >= 0.0
            && s.duration > 0.0;
        let gain_ok = !s.gain.is_empty()
            && s.gain.len() <= MAX_GAIN_POINTS
            && s.gain.iter().all(|p| {
                p[0].is_finite()
                    && p[1].is_finite()
                    && (0.0..=crate::timeline::MAX_VOLUME).contains(&p[1])
            })
            && s.gain.windows(2).all(|w| w[1][0] > w[0][0]);
        if !ok || !gain_ok {
            issues.push(format!(
                "sound {} has an invalid time or gain curve (1 to {MAX_GAIN_POINTS} increasing points, gain 0 to 2)",
                i + 1
            ));
        }
        if s.path.trim().is_empty() {
            issues.push(format!("sound {} has no file", i + 1));
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(start: f64, duration: f64, gain: Vec<[f64; 2]>) -> AudioSegment {
        AudioSegment {
            path: format!("C:/x/{start}.mp3"),
            start,
            duration,
            trim_in: 1.0,
            gain,
        }
    }

    #[test]
    fn nothing_to_hear_gives_no_graph() {
        assert!(audio_graph(&[], 5.0).is_none());
        assert!(audio_graph(&[seg(0.0, 1.0, vec![[0.0, 1.0]])], 0.0).is_none());
    }

    #[test]
    fn flat_gain_is_a_plain_volume() {
        let g = audio_graph(&[seg(2.0, 3.0, vec![[0.0, 0.5], [3.0, 0.5]])], 8.0).unwrap();
        assert_eq!(g.inputs.len(), 1);
        assert!(
            g.filter.contains("volume=0.5,adelay=2000:all=1[a0]"),
            "{}",
            g.filter
        );
        assert!(g.filter.contains("atrim=start=1:duration=3"));
        assert!(
            g.filter.ends_with("apad=whole_dur=8,atrim=end=8[aout]"),
            "{}",
            g.filter
        );
    }

    #[test]
    fn a_fade_becomes_a_piecewise_expression() {
        let g = audio_graph(
            &[seg(
                0.0,
                4.0,
                vec![[0.0, 0.0], [1.0, 1.0], [3.0, 1.0], [4.0, 0.0]],
            )],
            4.0,
        )
        .unwrap();
        assert!(
            g.filter
                .contains("volume='lt(t,0)*0+gte(t,0)*lt(t,1)*(0+(1)*(t-0)/1)"),
            "{}",
            g.filter
        );
        assert!(g.filter.contains("+gte(t,4)*0':eval=frame"), "{}", g.filter);
    }

    #[test]
    fn several_sounds_are_mixed_with_one_input_each() {
        let g = audio_graph(
            &[
                seg(0.0, 2.0, vec![[0.0, 1.0]]),
                seg(1.0, 2.0, vec![[0.0, 1.0]]),
            ],
            3.0,
        )
        .unwrap();
        assert_eq!(g.inputs.len(), 2);
        assert!(g.filter.contains("[1:a]") && g.filter.contains("[2:a]"));
        assert!(
            g.filter
                .contains("[a0][a1]amix=inputs=2:duration=longest:normalize=0")
        );
    }

    #[test]
    fn bad_segments_are_reported() {
        assert!(audio_issues(&[seg(0.0, 1.0, vec![[0.0, 1.0]])]).is_empty());
        assert_eq!(audio_issues(&[seg(0.0, 1.0, vec![])]).len(), 1);
        assert_eq!(audio_issues(&[seg(0.0, 1.0, vec![[0.0, 3.0]])]).len(), 1);
        assert_eq!(
            audio_issues(&[seg(0.0, 1.0, vec![[1.0, 1.0], [0.5, 1.0]])]).len(),
            1
        );
        assert_eq!(audio_issues(&[seg(-1.0, 1.0, vec![[0.0, 1.0]])]).len(), 1);
    }
}
