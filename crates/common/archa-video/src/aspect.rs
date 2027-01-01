//! Ratio presets and the pixel size of an export.

use crate::spec::Aspect;

pub const PRESETS: [(&str, Aspect); 5] = [
    (
        "9:16",
        Aspect {
            width: 9,
            height: 16,
        },
    ),
    (
        "1:1",
        Aspect {
            width: 1,
            height: 1,
        },
    ),
    (
        "4:5",
        Aspect {
            width: 4,
            height: 5,
        },
    ),
    (
        "16:9",
        Aspect {
            width: 16,
            height: 9,
        },
    ),
    (
        "21:9",
        Aspect {
            width: 21,
            height: 9,
        },
    ),
];

/// Largest side an export may have (keeps frames and FFmpeg memory sane).
pub const MAX_SIDE: u32 = 4096;
pub const MIN_SIDE: u32 = 64;
/// Resolution = pixels of the SHORT side (1080 = 1080p for 16:9 and 1080 x 1920 for 9:16).
pub const MIN_RESOLUTION: u32 = 240;
pub const MAX_RESOLUTION: u32 = 2160;
pub const DEFAULT_RESOLUTION: u32 = 1080;

impl Aspect {
    /// `"9:16"` style text to an aspect. Accepts `W:H` and `WxH`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (w, h) = text.trim().split_once([':', 'x', 'X'])?;
        let (width, height) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
        (width > 0 && height > 0).then_some(Self { width, height })
    }

    /// Reduced text such as `9:16`; a preset keeps its name.
    #[must_use]
    pub fn label(self) -> String {
        let g = gcd(self.width, self.height).max(1);
        format!("{}:{}", self.width / g, self.height / g)
    }

    #[must_use]
    pub fn ratio(self) -> f64 {
        f64::from(self.width) / f64::from(self.height)
    }

    /// Pixel size with the short side equal to `short_side` (clamped to `MIN_SIDE..=MAX_SIDE`), both sides even (H.264
    /// needs even sizes). When the long side would pass `MAX_SIDE` (21:9 at 4K), the whole frame is scaled down to fit.
    /// Returns `None` when the ratio is so extreme that no size fits.
    #[must_use]
    pub fn pixels(self, short_side: u32) -> Option<(u32, u32)> {
        let ratio = self.ratio();
        let long_ratio = ratio.max(1.0 / ratio);
        let short =
            f64::from(short_side.clamp(MIN_SIDE, MAX_SIDE)).min(f64::from(MAX_SIDE) / long_ratio);
        let (w, h) = if ratio >= 1.0 {
            ((short * ratio).round(), short.round())
        } else {
            (short.round(), (short / ratio).round())
        };
        let (w, h) = (even(w), even(h));
        (w >= MIN_SIDE && h >= MIN_SIDE && w <= MAX_SIDE && h <= MAX_SIDE).then_some((w, h))
    }
}

/// Rounds down to an even whole number; callers pass small positive values (a side is at most a few thousand).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn even(v: f64) -> u32 {
    let n = v.max(0.0) as u32;
    n - n % 2
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_presets_and_free_form() {
        assert_eq!(
            Aspect::parse("9:16"),
            Some(Aspect {
                width: 9,
                height: 16
            })
        );
        assert_eq!(
            Aspect::parse("1920x1080"),
            Some(Aspect {
                width: 1920,
                height: 1080
            })
        );
        assert_eq!(Aspect::parse("0:5"), None);
        assert_eq!(Aspect::parse("wide"), None);
    }

    #[test]
    fn label_reduces() {
        assert_eq!(
            Aspect {
                width: 1920,
                height: 1080
            }
            .label(),
            "16:9"
        );
        assert_eq!(
            Aspect {
                width: 9,
                height: 16
            }
            .label(),
            "9:16"
        );
    }

    #[test]
    fn pixels_are_even_and_keep_the_short_side() {
        assert_eq!(
            Aspect {
                width: 16,
                height: 9
            }
            .pixels(1080),
            Some((1920, 1080))
        );
        assert_eq!(
            Aspect {
                width: 9,
                height: 16
            }
            .pixels(1080),
            Some((1080, 1920))
        );
        assert_eq!(
            Aspect {
                width: 1,
                height: 1
            }
            .pixels(1080),
            Some((1080, 1080))
        );
        assert_eq!(
            Aspect {
                width: 4,
                height: 5
            }
            .pixels(1080),
            Some((1080, 1350))
        );
        assert_eq!(
            Aspect {
                width: 21,
                height: 9
            }
            .pixels(1080),
            Some((2520, 1080))
        );
        let (w, h) = Aspect {
            width: 7,
            height: 3,
        }
        .pixels(721)
        .unwrap();
        assert!(w % 2 == 0 && h % 2 == 0);
    }

    #[test]
    fn long_side_is_capped_at_4k_ultrawide() {
        let (w, h) = Aspect {
            width: 21,
            height: 9,
        }
        .pixels(2160)
        .unwrap();
        assert!(w <= MAX_SIDE && h < 2160 && w % 2 == 0 && h % 2 == 0);
        assert_eq!(
            Aspect {
                width: 16,
                height: 9
            }
            .pixels(2160),
            Some((3840, 2160))
        );
        assert_eq!(
            Aspect {
                width: 9,
                height: 16
            }
            .pixels(2160),
            Some((2160, 3840))
        );
    }

    #[test]
    fn extreme_ratio_is_refused() {
        assert_eq!(
            Aspect {
                width: 100,
                height: 1
            }
            .pixels(1080),
            None
        );
    }
}
