use serde::{Deserialize, Serialize};

/// Named export quality levels shown in the UI (4-stop slider matching Electron 1.20.0).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", ts(export))]
pub enum QualityPreset {
    Draft,
    Standard,
    High,
    Print,
}

/// Concrete numbers a renderer needs (matches Electron 1.20.0 `PRESET_INFO`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportQuality {
    /// Target resolution for raster images.
    pub dpi: u32,
    /// Downsample only when an image is more than this % above `dpi`.
    pub downsample_above: u32,
    /// JPEG quality 1-100 for photographic images.
    pub jpeg_quality: u8,
    /// Target resolution for rasterized effects (blur, soft shadows).
    pub effect_dpi: u32,
    /// Strip metadata (`Metadata` / `Info` dict) for smaller/cleaner output.
    pub strip_metadata: bool,
    /// Convert output colours to grayscale.
    pub grayscale: bool,
}

impl ExportQuality {
    #[must_use]
    pub fn from_preset(preset: QualityPreset) -> Self {
        match preset {
            QualityPreset::Draft => Self {
                dpi: 72,
                downsample_above: 20,
                jpeg_quality: 60,
                effect_dpi: 96,
                strip_metadata: true,
                grayscale: false,
            },
            QualityPreset::Standard => Self {
                dpi: 150,
                downsample_above: 20,
                jpeg_quality: 80,
                effect_dpi: 150,
                strip_metadata: true,
                grayscale: false,
            },
            QualityPreset::High => Self {
                dpi: 220,
                downsample_above: 20,
                jpeg_quality: 88,
                effect_dpi: 220,
                strip_metadata: true,
                grayscale: false,
            },
            QualityPreset::Print => Self {
                dpi: 300,
                downsample_above: 20,
                jpeg_quality: 92,
                effect_dpi: 300,
                strip_metadata: true,
                grayscale: false,
            },
        }
    }
}
