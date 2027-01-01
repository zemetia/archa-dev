//! Spec and scene-code validation. Every function returns the full list of problems (empty = valid) so the agent
//! can fix them all in one round.

use std::collections::BTreeSet;

use crate::aspect::{MAX_RESOLUTION, MAX_SIDE, MIN_RESOLUTION, MIN_SIDE};
use crate::presets;
use crate::rules::rules;
use crate::spec::{ParamValue, SPEC_VERSION, Shot, VideoSpec};

pub const FPS_CHOICES: [u32; 3] = [24, 30, 60];
pub const MAX_SHOTS: usize = 24;
pub const MIN_SHOT_SECONDS: f64 = 0.5;
pub const MAX_SHOT_SECONDS: f64 = 60.0;
pub const MAX_TOTAL_SECONDS: f64 = 120.0;

/// Identifiers used in file names and `ctx.params`: letters, digits, `-` and `_`.
#[must_use]
pub fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[must_use]
pub fn validate_spec(spec: &VideoSpec) -> Vec<String> {
    let mut issues = Vec::new();
    if spec.version > SPEC_VERSION {
        issues.push(format!(
            "this project was made by a newer ArchaDev (format {}, this app reads up to {SPEC_VERSION})",
            spec.version
        ));
    }
    if !is_safe_id(&spec.id) {
        issues.push(format!(
            "id \"{}\" must use letters, digits, - and _ only",
            spec.id
        ));
    }
    if spec.name.trim().is_empty() {
        issues.push("name is empty".to_owned());
    }
    if !(MIN_RESOLUTION..=MAX_RESOLUTION).contains(&spec.resolution) {
        issues.push(format!(
            "resolution {} must be between {MIN_RESOLUTION} and {MAX_RESOLUTION} (pixels of the short side; 2160 is 4K)",
            spec.resolution
        ));
    } else if spec.aspect.pixels(spec.resolution).is_none() {
        issues.push(format!(
            "aspect {}:{} is not usable (both sides must stay between {MIN_SIDE} and {MAX_SIDE} px at {} short side)",
            spec.aspect.width, spec.aspect.height, spec.resolution
        ));
    }
    if !FPS_CHOICES.contains(&spec.fps) {
        issues.push(format!("fps {} must be one of {FPS_CHOICES:?}", spec.fps));
    }
    if spec.shots.is_empty() || spec.shots.len() > MAX_SHOTS {
        issues.push(format!(
            "a video needs 1 to {MAX_SHOTS} shots, got {}",
            spec.shots.len()
        ));
    }
    if spec.duration() > MAX_TOTAL_SECONDS {
        issues.push(format!(
            "total duration {:.1}s is above {MAX_TOTAL_SECONDS}s",
            spec.duration()
        ));
    }
    let mut seen = BTreeSet::new();
    for shot in &spec.shots {
        if !seen.insert(shot.id.as_str()) {
            issues.push(format!("duplicate shot id \"{}\"", shot.id));
        }
        issues.extend(validate_shot(shot));
    }
    issues.extend(crate::timeline_check::timeline_issues(spec));
    issues
}

fn validate_shot(shot: &Shot) -> Vec<String> {
    let at = |msg: String| format!("shot \"{}\": {msg}", shot.id);
    let mut issues = Vec::new();
    if !is_safe_id(&shot.id) {
        issues.push(at("id must use letters, digits, - and _ only".to_owned()));
    }
    if !(MIN_SHOT_SECONDS..=MAX_SHOT_SECONDS).contains(&shot.duration) {
        issues.push(at(format!(
            "duration {} must be {MIN_SHOT_SECONDS} to {MAX_SHOT_SECONDS} seconds",
            shot.duration
        )));
    }
    let cam = &shot.camera;
    if presets::preset(&cam.preset).is_none() {
        issues.push(at(format!("unknown camera preset \"{}\"", cam.preset)));
    }
    if !presets::catalogue().easings.contains(&cam.easing) {
        issues.push(at(format!("unknown easing \"{}\"", cam.easing)));
    }
    for (name, v) in [("speed", cam.speed), ("distance", cam.distance)] {
        if !(0.1..=3.0).contains(&v) {
            issues.push(at(format!("camera {name} {v} must be 0.1 to 3")));
        }
    }
    let mut keys = BTreeSet::new();
    for p in &shot.params {
        if !is_safe_id(&p.key) || !keys.insert(p.key.as_str()) {
            issues.push(at(format!(
                "param key \"{}\" is invalid or repeated",
                p.key
            )));
        }
        match &p.value {
            ParamValue::Number(n) => {
                if p.min.is_some_and(|m| *n < m) || p.max.is_some_and(|m| *n > m) {
                    issues.push(at(format!("param \"{}\" is outside its min/max", p.key)));
                }
            }
            ParamValue::Color(c) => {
                if !is_hex_color(c) {
                    issues.push(at(format!(
                        "param \"{}\" colour \"{c}\" must look like #rrggbb",
                        p.key
                    )));
                }
            }
        }
    }
    issues
}

pub(crate) fn is_hex_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Scene code must define `renderAt` and avoid everything that breaks determinism or the sandbox.
#[must_use]
pub fn validate_scene_code(code: &str) -> Vec<String> {
    let rules = rules();
    let mut issues = Vec::new();
    if code.len() > rules.max_code_bytes {
        issues.push(format!(
            "scene code is {} bytes, the limit is {}",
            code.len(),
            rules.max_code_bytes
        ));
    }
    let stripped = strip_comments(code);
    if !defines_entry(&stripped, &rules.entry) {
        issues.push(format!(
            "scene code must define `function {}(t, ctx)`",
            rules.entry
        ));
    }
    for token in &rules.forbidden {
        if stripped.contains(token.as_str()) {
            issues.push(format!(
                "`{token}` is not allowed in scene code (animation must depend on t only)"
            ));
        }
    }
    issues
}

fn defines_entry(code: &str, entry: &str) -> bool {
    [
        format!("function {entry}"),
        format!("{entry} ="),
        format!("{entry}="),
    ]
    .iter()
    .any(|needle| code.contains(needle.as_str()))
}

/// Drops `// line` and `/* block */` comments so words in comments do not trip the rules.
fn strip_comments(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let mut chars = code.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' {
                if let Some(n) = chars.next() {
                    out.push(n);
                }
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => {
                for n in chars.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut prev = ' ';
                for n in chars.by_ref() {
                    if prev == '*' && n == '/' {
                        break;
                    }
                    prev = n;
                }
            }
            ('"' | '\'' | '`', _) => {
                quote = Some(c);
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::spec::{Aspect, CameraSpec, VideoStyle};

    fn shot(id: &str) -> Shot {
        Shot {
            id: id.to_owned(),
            title: "Hero".to_owned(),
            description: String::new(),
            duration: 3.0,
            camera: CameraSpec {
                preset: "push-in".to_owned(),
                speed: 1.0,
                distance: 1.0,
                easing: "easeInOut".to_owned(),
                extra: BTreeMap::new(),
            },
            params: Vec::new(),
            assets: Vec::new(),
        }
    }

    fn spec() -> VideoSpec {
        VideoSpec {
            id: "v1".to_owned(),
            name: "Perfume".to_owned(),
            prompt: String::new(),
            aspect: Aspect {
                width: 9,
                height: 16,
            },
            resolution: 1080,
            fps: 30,
            style: VideoStyle::ThreeD,
            shots: vec![shot("s1")],
            version: crate::spec::SPEC_VERSION,
            tracks: Vec::new(),
            transitions: Vec::new(),
            poster: None,
        }
    }

    #[test]
    fn a_good_spec_has_no_issues() {
        assert!(validate_spec(&spec()).is_empty());
    }

    #[test]
    fn reports_every_problem_at_once() {
        let mut s = spec();
        s.resolution = 100;
        assert!(
            validate_spec(&s)
                .iter()
                .any(|i| i.contains("resolution 100"))
        );
        s.resolution = 3000;
        assert!(
            validate_spec(&s)
                .iter()
                .any(|i| i.contains("resolution 3000"))
        );
        s.resolution = 2160;
        assert!(validate_spec(&s).is_empty());
        s.fps = 25;
        s.shots[0].camera.preset = "zoom".to_owned();
        s.shots[0].duration = 0.1;
        s.shots.push(shot("s1"));
        let issues = validate_spec(&s);
        assert!(issues.iter().any(|i| i.contains("fps 25")));
        assert!(issues.iter().any(|i| i.contains("unknown camera preset")));
        assert!(issues.iter().any(|i| i.contains("duration")));
        assert!(issues.iter().any(|i| i.contains("duplicate shot id")));
    }

    #[test]
    fn spec_round_trips_through_json() {
        let s = spec();
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains("\"style\":\"3d\""));
        assert_eq!(serde_json::from_str::<VideoSpec>(&json).unwrap(), s);
    }

    #[test]
    fn scene_code_needs_render_at() {
        assert!(
            validate_scene_code("function renderAt(t, ctx) { ctx.mesh.rotation.y = t; }")
                .is_empty()
        );
        assert!(validate_scene_code("const renderAt = (t, ctx) => {};").is_empty());
        assert!(!validate_scene_code("function setup() {}").is_empty());
    }

    #[test]
    fn scene_code_rejects_clocks_and_network() {
        let code = "function renderAt(t){ fetch('x'); const n = Date.now(); Math.random(); }";
        let issues = validate_scene_code(code);
        assert_eq!(issues.len(), 3);
    }

    #[test]
    fn comments_do_not_trip_the_rules() {
        let code = "// never use Date.now\n/* fetch( */ function renderAt(t){}";
        assert!(validate_scene_code(code).is_empty());
    }
}
