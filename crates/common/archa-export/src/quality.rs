use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Named export quality levels shown in the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum QualityPreset {
    Draft,
    Standard,
    Print,
}

/// Concrete numbers a renderer needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportQuality {
    /// Target resolution for raster images.
    pub dpi: u32,
    /// JPEG quality 1-100 for photographic images.
    pub jpeg_quality: u8,
}

impl ExportQuality {
    #[must_use]
    pub fn from_preset(preset: QualityPreset) -> Self {
        match preset {
            QualityPreset::Draft => Self {
                dpi: 72,
                jpeg_quality: 60,
            },
            QualityPreset::Standard => Self {
                dpi: 150,
                jpeg_quality: 80,
            },
            QualityPreset::Print => Self {
                dpi: 300,
                jpeg_quality: 92,
            },
        }
    }
}
