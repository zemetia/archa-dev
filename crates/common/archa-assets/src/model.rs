//! Index records: what the library knows about each file.

use serde::{Deserialize, Serialize};

pub const INDEX_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "lowercase")]
pub enum AssetKind {
    Image,
    Svg,
    Video,
    Audio,
    #[serde(rename = "model3d")]
    Model3d,
    Texture,
    Font,
    Scene,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    Imported,
    Downloaded,
    AiGenerated,
    /// A render or export made by ArchaDev itself.
    Exported,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct AssetEntry {
    /// Library-relative path with `/` separators; unique.
    pub path: String,
    pub kind: AssetKind,
    pub origin: Origin,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub size: u64,
    /// Hex SHA-256 of the content (deduplication and thumbnail cache key).
    pub sha256: String,
    /// Unix seconds when it entered the library.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub added_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    /// Where it came from (URL or original file name), for the detail view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetIndex {
    pub version: u32,
    pub entries: Vec<AssetEntry>,
}

impl Default for AssetIndex {
    fn default() -> Self {
        Self {
            version: INDEX_VERSION,
            entries: Vec::new(),
        }
    }
}
