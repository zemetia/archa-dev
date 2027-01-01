//! Camera preset catalogue, read from the JSON the UI imports as well.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

const CATALOGUE_JSON: &str = include_str!("../data/camera-presets.json");

#[derive(Debug, Deserialize)]
pub struct PresetInfo {
    pub id: String,
    pub label: String,
    pub description: String,
    /// Preset specific parameters and their defaults.
    pub extra: BTreeMap<String, f64>,
}

#[derive(Debug, Deserialize)]
pub struct Catalogue {
    pub easings: Vec<String>,
    pub presets: Vec<PresetInfo>,
}

pub fn catalogue() -> &'static Catalogue {
    static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
    CATALOGUE
        .get_or_init(|| serde_json::from_str(CATALOGUE_JSON).expect("camera-presets.json is valid"))
}

#[must_use]
pub fn preset(id: &str) -> Option<&'static PresetInfo> {
    catalogue().presets.iter().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_has_ten_presets_with_unique_ids() {
        let ids: Vec<_> = catalogue().presets.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids.len(), 10);
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 10);
        assert!(preset("push-in").is_some());
        assert!(preset("nope").is_none());
    }
}
