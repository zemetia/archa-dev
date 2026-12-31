//! Text shaping helpers for pure-Rust PDF export: Base-14 font mapping (Helvetica / Times / Courier),
//! width metrics, word wrapping, `TextCase`, and `ListKind` formatting.

use archa_models::{FontStyle, ListKind, TextCase};

/// Base-14 PDF font family mapped from document `font_family`, `font_weight`, and `font_style`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfFont {
    Helvetica,
    HelveticaBold,
    HelveticaOblique,
    HelveticaBoldOblique,
    Times,
    TimesBold,
    TimesItalic,
    TimesBoldItalic,
    Courier,
    CourierBold,
    CourierOblique,
    CourierBoldOblique,
}

impl PdfFont {
    #[must_use]
    pub fn pick(family: &str, weight: u32, style: FontStyle) -> Self {
        let fam = family.to_ascii_lowercase();
        let bold = weight >= 600;
        let italic = style == FontStyle::Italic;
        let is_mono = fam.contains("mono")
            || fam.contains("courier")
            || fam.contains("consolas")
            || fam.contains("menlo")
            || fam.contains("fira code")
            || fam.contains("jetbrains")
            || fam.contains("source code")
            || fam.contains("ibm plex mono");
        let is_serif = !is_mono
            && (fam.contains("serif")
                || fam.contains("times")
                || fam.contains("georgia")
                || fam.contains("merriweather")
                || fam.contains("playfair")
                || fam.contains("fraunces")
                || fam.contains("garamond")
                || fam.contains("lora")
                || fam.contains("baskerville")
                || fam.contains("crimson")
                || fam.contains("palatino"));

        match (is_mono, is_serif, bold, italic) {
            (true, _, false, false) => Self::Courier,
            (true, _, true, false) => Self::CourierBold,
            (true, _, false, true) => Self::CourierOblique,
            (true, _, true, true) => Self::CourierBoldOblique,
            (false, true, false, false) => Self::Times,
            (false, true, true, false) => Self::TimesBold,
            (false, true, false, true) => Self::TimesItalic,
            (false, true, true, true) => Self::TimesBoldItalic,
            (false, false, false, false) => Self::Helvetica,
            (false, false, true, false) => Self::HelveticaBold,
            (false, false, false, true) => Self::HelveticaOblique,
            (false, false, true, true) => Self::HelveticaBoldOblique,
        }
    }

    #[must_use]
    pub const fn resource_name(self) -> &'static str {
        match self {
            Self::Helvetica => "F1",
            Self::HelveticaBold => "F2",
            Self::HelveticaOblique => "F3",
            Self::HelveticaBoldOblique => "F4",
            Self::Times => "F5",
            Self::TimesBold => "F6",
            Self::TimesItalic => "F7",
            Self::TimesBoldItalic => "F8",
            Self::Courier => "F9",
            Self::CourierBold => "F10",
            Self::CourierOblique => "F11",
            Self::CourierBoldOblique => "F12",
        }
    }

    #[must_use]
    pub const fn base_font_name(self) -> &'static str {
        match self {
            Self::Helvetica => "Helvetica",
            Self::HelveticaBold => "Helvetica-Bold",
            Self::HelveticaOblique => "Helvetica-Oblique",
            Self::HelveticaBoldOblique => "Helvetica-BoldOblique",
            Self::Times => "Times-Roman",
            Self::TimesBold => "Times-Bold",
            Self::TimesItalic => "Times-Italic",
            Self::TimesBoldItalic => "Times-BoldItalic",
            Self::Courier => "Courier",
            Self::CourierBold => "Courier-Bold",
            Self::CourierOblique => "Courier-Oblique",
            Self::CourierBoldOblique => "Courier-BoldOblique",
        }
    }

    #[must_use]
    pub const fn is_bold(self) -> bool {
        matches!(
            self,
            Self::HelveticaBold
                | Self::HelveticaBoldOblique
                | Self::TimesBold
                | Self::TimesBoldItalic
                | Self::CourierBold
                | Self::CourierBoldOblique
        )
    }

    #[must_use]
    pub const fn is_mono(self) -> bool {
        matches!(
            self,
            Self::Courier | Self::CourierBold | Self::CourierOblique | Self::CourierBoldOblique
        )
    }

    #[must_use]
    pub const fn is_serif(self) -> bool {
        matches!(
            self,
            Self::Times | Self::TimesBold | Self::TimesItalic | Self::TimesBoldItalic
        )
    }

    /// All 12 Base-14 variants in resource order (`F1`..`F12`).
    pub const ALL: [Self; 12] = [
        Self::Helvetica,
        Self::HelveticaBold,
        Self::HelveticaOblique,
        Self::HelveticaBoldOblique,
        Self::Times,
        Self::TimesBold,
        Self::TimesItalic,
        Self::TimesBoldItalic,
        Self::Courier,
        Self::CourierBold,
        Self::CourierOblique,
        Self::CourierBoldOblique,
    ];
}

/// Estimates text advance width in points for Base-14 fonts (including letter spacing).
#[must_use]
pub fn measure_text_pt(
    text: &str,
    font: PdfFont,
    font_size_pt: f64,
    letter_spacing_pt: f64,
) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    let bold_mul = if font.is_bold() && !font.is_mono() {
        1.06
    } else {
        1.0
    };
    let mut sum = 0.0_f64;
    let mut chars = 0usize;
    for ch in text.chars() {
        chars += 1;
        let em = if font.is_mono() {
            0.60
        } else if font.is_serif() {
            match ch {
                ' ' | '\t' => 0.25,
                'i' | 'l' | 'j' | '!' | '.' | ',' | ':' | ';' | '\'' | '|' => 0.278,
                'f' | 'r' | 't' | '(' | ')' | '[' | ']' | '-' => 0.333,
                'm' | 'w' | 'M' | 'W' => 0.833,
                'A'..='Z' => 0.667,
                _ => 0.47,
            }
        } else {
            // Helvetica / sans-serif width classes.
            match ch {
                ' ' | '\t' => 0.278,
                'i' | 'l' | '!' | '.' | ',' | ':' | ';' | '\'' | '|' => 0.222,
                'j' | 'I' | 't' | 'f' | '(' | ')' | '[' | ']' | '-' => 0.30,
                'r' => 0.333,
                'm' | 'w' | 'M' | 'W' | '@' | '%' => 0.833,
                'A'..='Z' => 0.667,
                '0'..='9' => 0.556,
                _ => 0.52,
            }
        };
        sum += em * bold_mul * font_size_pt;
    }
    #[allow(clippy::cast_precision_loss)]
    let spacing = if chars > 1 {
        (chars - 1) as f64 * letter_spacing_pt
    } else {
        0.0
    };
    (sum + spacing).max(0.0)
}

/// Applies `TextCase` transformation without mutating the source node.
#[must_use]
pub fn apply_text_case(text: &str, case: TextCase) -> String {
    match case {
        TextCase::None => text.to_owned(),
        TextCase::Upper => text.to_uppercase(),
        TextCase::Lower => text.to_lowercase(),
        TextCase::Title => {
            let mut out = String::with_capacity(text.len());
            let mut start_word = true;
            for ch in text.chars() {
                if ch.is_whitespace() {
                    start_word = true;
                    out.push(ch);
                } else if start_word {
                    for u in ch.to_uppercase() {
                        out.push(u);
                    }
                    start_word = false;
                } else {
                    for l in ch.to_lowercase() {
                        out.push(l);
                    }
                }
            }
            out
        }
    }
}

/// Prefixes lines with list markers matching `ListKind`.
#[must_use]
pub fn display_lines(text: &str, case: TextCase, list: ListKind) -> Vec<String> {
    let transformed = apply_text_case(text, case);
    transformed
        .split('\n')
        .enumerate()
        .map(|(i, line)| match list {
            ListKind::None => line.to_owned(),
            ListKind::Bullet => format!("•  {line}"),
            ListKind::Number => format!("{}.  {line}", i + 1),
        })
        .collect()
}
