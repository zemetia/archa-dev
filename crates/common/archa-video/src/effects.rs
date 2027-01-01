//! Effects and transitions catalogue, read from `data/effects.json` (shared with the UI).

use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::animation::{EffectKind, TransitionKind};
use crate::timeline::ClipKind;

const CATALOGUE_JSON: &str = include_str!("../data/effects.json");

/// Limits on keyframes per animated property.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyframeLimits {
    pub per_property: usize,
}

/// Allowed transition duration bounds and default (seconds).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransitionDuration {
    pub min: f64,
    pub max: f64,
    pub default: f64,
}

/// Metadata for one transition kind.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransitionInfo {
    pub kind: TransitionKind,
    pub label: String,
}

/// Metadata and numeric bounds for one effect parameter.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamInfo {
    pub key: String,
    pub label: String,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub default: f64,
}

/// Metadata for one effect kind.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectInfo {
    pub kind: EffectKind,
    pub label: String,
    pub clip_kinds: Vec<ClipKind>,
    #[serde(default)]
    pub easing: bool,
    #[serde(default)]
    pub variant: Option<String>,
    #[serde(default)]
    pub params: Vec<ParamInfo>,
}

/// Parsed contents of `data/effects.json`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalogue {
    pub keyframe_limits: KeyframeLimits,
    pub layout_properties: Vec<String>,
    pub text_properties: Vec<String>,
    pub audio_properties: Vec<String>,
    pub transition_duration: TransitionDuration,
    pub transitions: Vec<TransitionInfo>,
    pub text_variants: Vec<String>,
    pub effects: Vec<EffectInfo>,
}

/// Returns the static effects catalogue parsed from `data/effects.json`.
pub fn catalogue() -> &'static Catalogue {
    static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
    CATALOGUE.get_or_init(|| serde_json::from_str(CATALOGUE_JSON).expect("effects.json is valid"))
}

/// Looks up metadata for the given [`EffectKind`].
///
/// # Panics
/// Panics only if `data/effects.json` is missing an entry for `kind` (caught by unit tests).
#[must_use]
pub fn effect_info(kind: EffectKind) -> &'static EffectInfo {
    catalogue()
        .effects
        .iter()
        .find(|e| e.kind == kind)
        .expect("every EffectKind is listed in effects.json")
}

/// Returns the default parameter values for an effect kind.
#[must_use]
pub fn default_params(kind: EffectKind) -> BTreeMap<String, f64> {
    effect_info(kind)
        .params
        .iter()
        .map(|p| (p.key.clone(), p.default))
        .collect()
}

/// Returns the camelCase name of an [`EffectKind`], matching `data/effects.json`.
#[must_use]
pub fn effect_kind_name(kind: EffectKind) -> &'static str {
    match kind {
        EffectKind::FadeIn => "fadeIn",
        EffectKind::FadeOut => "fadeOut",
        EffectKind::Blur => "blur",
        EffectKind::KenBurns => "kenBurns",
        EffectKind::ColorGrade => "colorGrade",
        EffectKind::TextIn => "textIn",
        EffectKind::TextOut => "textOut",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_EFFECTS: [EffectKind; 7] = [
        EffectKind::FadeIn,
        EffectKind::FadeOut,
        EffectKind::Blur,
        EffectKind::KenBurns,
        EffectKind::ColorGrade,
        EffectKind::TextIn,
        EffectKind::TextOut,
    ];

    #[test]
    fn all_effect_kinds_exist_in_catalogue() {
        for kind in ALL_EFFECTS {
            let info = effect_info(kind);
            assert_eq!(info.kind, kind);
            assert!(!info.label.is_empty());
            assert!(!info.clip_kinds.is_empty());
        }
        assert_eq!(catalogue().effects.len(), ALL_EFFECTS.len());
    }

    #[test]
    fn default_params_match_catalogue_bounds() {
        for kind in ALL_EFFECTS {
            let info = effect_info(kind);
            let defaults = default_params(kind);
            assert_eq!(defaults.len(), info.params.len());
            for p in &info.params {
                let v = defaults[&p.key];
                assert!(v >= p.min && v <= p.max, "{kind:?}.{} out of range", p.key);
            }
        }
    }

    #[test]
    fn transition_catalogue_matches_enum() {
        let kinds: Vec<_> = catalogue().transitions.iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TransitionKind::Crossfade,
                TransitionKind::SlideLeft,
                TransitionKind::SlideRight,
                TransitionKind::WipeLeft,
                TransitionKind::WipeRight,
            ]
        );
    }
}
