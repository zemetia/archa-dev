//! Font resolution, glyph subsetting (`subsetter` + `ttf-parser`), and PDF Type0/CIDFont embedding.
//!
//! - Resolves document fonts from optional custom `font_resolver` / `font_dirs` and OS system font dirs.
//! - Subsets embedded fonts to ONLY the glyphs actually used in the exported PDF (plus `.notdef`).
//! - Emits exact `ToUnicode` CMaps so text stays selectable and searchable in PDF readers.
//! - Falls back to Base-14 only when no local font file matches, recording an explicit warning.
//! - For characters outside WinAnsi or missing from the primary font (CJK, emoji, etc.), searches
//!   standalone `.ttf`/`.otf` fallback fonts and reports explicit warnings for any still-unrenderable chars.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use archa_models::FontStyle;
use flate2::read::ZlibDecoder;
use subsetter::GlyphRemapper;
use ttf_parser::{Face, name_id};

use crate::pdf::text::{PdfFont, measure_text_pt};
use crate::pdf::writer::deflate_level9;

/// Static Latin TTF fonts instanced from `@fontsource-variable/*` (SIL OFL-1.1) and zlib-compressed
/// so Inter, Outfit, and Geist Mono embed identically on every OS without falling back to Helvetica.
/// Each exported PDF still subsets these to only the glyphs actually used.
struct BundledFont {
    family_lower: &'static str,
    weight: u16,
    italic: bool,
    compressed_ttf: &'static [u8],
}

const BUNDLED_FONTS: &[BundledFont] = &[
    BundledFont {
        family_lower: "inter",
        weight: 400,
        italic: false,
        compressed_ttf: include_bytes!("../../assets/fonts/inter-400.ttf.z"),
    },
    BundledFont {
        family_lower: "inter",
        weight: 500,
        italic: false,
        compressed_ttf: include_bytes!("../../assets/fonts/inter-500.ttf.z"),
    },
    BundledFont {
        family_lower: "inter",
        weight: 600,
        italic: false,
        compressed_ttf: include_bytes!("../../assets/fonts/inter-600.ttf.z"),
    },
    BundledFont {
        family_lower: "inter",
        weight: 700,
        italic: false,
        compressed_ttf: include_bytes!("../../assets/fonts/inter-700.ttf.z"),
    },
    BundledFont {
        family_lower: "inter",
        weight: 800,
        italic: false,
        compressed_ttf: include_bytes!("../../assets/fonts/inter-800.ttf.z"),
    },
    BundledFont {
        family_lower: "outfit",
        weight: 400,
        italic: false,
        compressed_ttf: include_bytes!("../../assets/fonts/outfit-400.ttf.z"),
    },
    BundledFont {
        family_lower: "outfit",
        weight: 500,
        italic: false,
        compressed_ttf: include_bytes!("../../assets/fonts/outfit-500.ttf.z"),
    },
    BundledFont {
        family_lower: "outfit",
        weight: 600,
        italic: false,
        compressed_ttf: include_bytes!("../../assets/fonts/outfit-600.ttf.z"),
    },
    BundledFont {
        family_lower: "outfit",
        weight: 700,
        italic: false,
        compressed_ttf: include_bytes!("../../assets/fonts/outfit-700.ttf.z"),
    },
    BundledFont {
        family_lower: "geist mono",
        weight: 400,
        italic: false,
        compressed_ttf: include_bytes!("../../assets/fonts/geist-mono-400.ttf.z"),
    },
    BundledFont {
        family_lower: "geist mono",
        weight: 500,
        italic: false,
        compressed_ttf: include_bytes!("../../assets/fonts/geist-mono-500.ttf.z"),
    },
    BundledFont {
        family_lower: "geist mono",
        weight: 600,
        italic: false,
        compressed_ttf: include_bytes!("../../assets/fonts/geist-mono-600.ttf.z"),
    },
    BundledFont {
        family_lower: "geist mono",
        weight: 700,
        italic: false,
        compressed_ttf: include_bytes!("../../assets/fonts/geist-mono-700.ttf.z"),
    },
];

fn pick_bundled_font(
    family_lower: &str,
    target_weight: u16,
    target_italic: bool,
) -> Option<&'static BundledFont> {
    BUNDLED_FONTS
        .iter()
        .filter(|b| b.family_lower == family_lower)
        .min_by_key(|b| {
            let italic_penalty = i32::from(b.italic != target_italic) * 1000;
            let weight_diff = (i32::from(b.weight) - i32::from(target_weight)).abs();
            italic_penalty + weight_diff
        })
}

fn decompress_bundled_font(font: &BundledFont) -> Option<Vec<u8>> {
    let mut dec = ZlibDecoder::new(font.compressed_ttf);
    let mut out = Vec::new();
    dec.read_to_end(&mut out).ok()?;
    Some(out)
}

/// Optional callback used to supply raw TTF/OTF bytes for a requested `(family, weight, style)`.
pub type FontResolver<'a> = &'a dyn Fn(&str, u32, FontStyle) -> Option<Vec<u8>>;

/// One indexed standalone TrueType/OpenType font file on disk.
#[derive(Clone, Debug)]
struct FontEntry {
    family_lower: String,
    weight: u16,
    italic: bool,
    path: PathBuf,
}

static SYSTEM_FONTS: OnceLock<Vec<FontEntry>> = OnceLock::new();

fn system_font_index() -> &'static [FontEntry] {
    SYSTEM_FONTS.get_or_init(|| {
        let mut entries = Vec::new();
        for dir in system_font_dirs() {
            scan_font_dir(&dir, &mut entries);
        }
        entries
    })
}

fn system_font_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(target_os = "windows")]
    {
        if let Ok(windir) = std::env::var("WINDIR") {
            dirs.push(PathBuf::from(windir).join("Fonts"));
        } else {
            dirs.push(PathBuf::from(r"C:\Windows\Fonts"));
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Microsoft\\Windows\\Fonts"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        dirs.push(PathBuf::from("/System/Library/Fonts"));
        dirs.push(PathBuf::from("/Library/Fonts"));
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(PathBuf::from(home).join("Library/Fonts"));
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        dirs.push(PathBuf::from("/usr/share/fonts"));
        dirs.push(PathBuf::from("/usr/local/share/fonts"));
        if let Ok(home) = std::env::var("HOME") {
            let home = PathBuf::from(home);
            dirs.push(home.join(".local/share/fonts"));
            dirs.push(home.join(".fonts"));
        }
    }
    dirs
}

fn scan_font_dir(dir: &Path, out: &mut Vec<FontEntry>) {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_font_dir(&path, out);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        if !matches!(ext.as_deref(), Some("ttf" | "otf")) {
            continue;
        }
        // Skip very large font files during indexing? No, just mmap-like read header?
        // Actually reading metadata for typical font dirs is fast, and we guard with 64 MB cap.
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.len() > 64 * 1024 * 1024 {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if let Ok(face) = Face::parse(&bytes, 0) {
            let (families, weight, italic) = extract_face_metadata(&face);
            for family_lower in families {
                out.push(FontEntry {
                    family_lower,
                    weight,
                    italic,
                    path: path.clone(),
                });
            }
        }
    }
}

fn extract_face_metadata(face: &Face<'_>) -> (BTreeSet<String>, u16, bool) {
    let mut families = BTreeSet::new();
    for name in face.names() {
        if matches!(name.name_id, name_id::FAMILY | name_id::TYPOGRAPHIC_FAMILY)
            && let Some(s) = name.to_string()
        {
            let trimmed = s.trim().to_ascii_lowercase();
            if !trimmed.is_empty() {
                families.insert(trimmed);
            }
        }
    }
    let weight = face.weight().to_number();
    let italic = face.is_italic() || face.is_oblique();
    (families, weight, italic)
}

/// Returns true if `ch` is directly representable in PDF WinAnsiEncoding (matching `pdf_escape`).
#[must_use]
pub fn is_winansi(ch: char) -> bool {
    ch.is_ascii()
        || matches!(
            ch,
            '\u{20AC}'
                | '\u{2026}'
                | '\u{2018}'
                | '\u{2019}'
                | '\u{201C}'
                | '\u{201D}'
                | '\u{2022}'
                | '\u{2013}'
                | '\u{2014}'
                | '\u{2122}'
                | '\u{00A0}'..='\u{00FF}'
        )
}

/// Key uniquely identifying a resolved embedded font face.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum FontKey {
    Custom(String),
    Bundled(&'static str, u16, bool),
    Path(PathBuf),
}

/// Subsetted embedded font ready to write as PDF `Type0` / `CIDFontType2` (or `CIDFontType0`).
pub struct EmbeddedPdfFont {
    pub resource_name: String,
    pub base_font_name: String,
    pub is_cff: bool,
    pub subset_data: Vec<u8>,
    pub bbox: [i32; 4],
    pub ascent: i32,
    pub descent: i32,
    pub cap_height: i32,
    pub italic_angle: f32,
    pub flags: u32,
    pub stem_v: i32,
    /// `new_gid -> width` in 1000-em units.
    pub widths: BTreeMap<u16, f64>,
    /// `new_gid -> Unicode char` for `ToUnicode` CMap.
    pub to_unicode: BTreeMap<u16, char>,
    /// `char -> (new_gid, advance_em)` for content stream encoding & exact width measurement.
    pub char_map: HashMap<char, (u16, f64)>,
}

/// A contiguous run of text that uses a single PDF font resource.
pub struct ShapedRun {
    pub resource_name: String,
    pub is_embedded: bool,
    /// For embedded fonts: uppercase hex string of 2-byte big-endian subset CIDs.
    /// For Base-14 fonts: raw UTF-8 text (caller passes through `pdf_escape`).
    pub payload: String,
    pub width_pt: f64,
}

enum LoadedFont {
    Embedded {
        key: FontKey,
        bytes: Arc<Vec<u8>>,
        ps_name: String,
        is_cff: bool,
        used_chars: BTreeSet<char>,
    },
}

/// Manages font resolution, pre-pass glyph collection, subsetting, and warnings for one PDF export.
pub struct FontRegistry<'a> {
    extra_entries: Vec<FontEntry>,
    font_resolver: Option<FontResolver<'a>>,
    loaded_bytes: HashMap<FontKey, Arc<Vec<u8>>>,
    /// `font_key -> Embedded slot index` in `embedded_slots`.
    slot_by_key: HashMap<FontKey, usize>,
    embedded_slots: Vec<LoadedFont>,
    /// `(family_lower, bold, italic) -> resolved primary FontKey` (or `None` when not found locally).
    resolution_cache: HashMap<(String, bool, bool), Option<FontKey>>,
    /// Base-14 fallback fonts actually referenced by this document.
    pub used_base14: BTreeSet<String>,
    /// Finalized subset fonts keyed by `FontKey`.
    finalized: Vec<EmbeddedPdfFont>,
    finalized_by_key: HashMap<FontKey, usize>,
    /// Deduplicated warning keys.
    warned_fallback: BTreeSet<(String, bool, bool)>,
    warned_missing_glyphs: BTreeMap<String, BTreeSet<char>>,
    pub warnings: Vec<String>,
    /// Whether `finalize()` has run.
    is_finalized: bool,
    /// Preferred fallback font paths checked when a glyph is missing.
    fallback_paths: Vec<PathBuf>,
    fallback_loaded: bool,
}

impl<'a> FontRegistry<'a> {
    pub fn new(font_dirs: &[PathBuf], font_resolver: Option<FontResolver<'a>>) -> Self {
        let mut extra_entries = Vec::new();
        for dir in font_dirs {
            scan_font_dir(dir, &mut extra_entries);
        }
        Self {
            extra_entries,
            font_resolver,
            loaded_bytes: HashMap::new(),
            slot_by_key: HashMap::new(),
            embedded_slots: Vec::new(),
            resolution_cache: HashMap::new(),
            used_base14: BTreeSet::new(),
            finalized: Vec::new(),
            finalized_by_key: HashMap::new(),
            warned_fallback: BTreeSet::new(),
            warned_missing_glyphs: BTreeMap::new(),
            warnings: Vec::new(),
            is_finalized: false,
            fallback_paths: Vec::new(),
            fallback_loaded: false,
        }
    }

    #[must_use]
    pub fn embedded_fonts(&self) -> &[EmbeddedPdfFont] {
        &self.finalized
    }

    /// Pre-pass: records every character drawn with `(family, weight, style)` so exact glyph subsets
    /// can be generated before writing PDF content streams.
    pub fn register_text(&mut self, family: &str, weight: u32, style: FontStyle, text: &str) {
        if text.is_empty() {
            return;
        }
        let primary_key = self.resolve_primary(family, weight, style);
        if let Some(key) = primary_key {
            for ch in text.chars() {
                if ch == '\r' || ch == '\n' {
                    continue;
                }
                if self.font_has_glyph(&key, ch) {
                    self.mark_char_used(&key, ch);
                } else if let Some(fb_key) = self.find_fallback_for_char(ch) {
                    self.mark_char_used(&fb_key, ch);
                } else {
                    self.warned_missing_glyphs
                        .entry(family.to_owned())
                        .or_default()
                        .insert(ch);
                }
            }
        } else {
            let base = PdfFont::pick(family, weight, style);
            self.record_fallback_warning(family, weight, style, base);
            let mut used_b14 = false;
            for ch in text.chars() {
                if ch == '\r' || ch == '\n' {
                    continue;
                }
                if is_winansi(ch) {
                    used_b14 = true;
                } else if let Some(fb_key) = self.find_fallback_for_char(ch) {
                    self.mark_char_used(&fb_key, ch);
                } else {
                    self.warned_missing_glyphs
                        .entry(family.to_owned())
                        .or_default()
                        .insert(ch);
                    used_b14 = true;
                }
            }
            if used_b14 {
                self.used_base14.insert(base.resource_name().to_owned());
            }
        }
    }

    /// Runs `subsetter::subset` on every referenced embedded font and builds final `EmbeddedPdfFont`s.
    pub fn finalize(&mut self) {
        if self.is_finalized {
            return;
        }
        self.is_finalized = true;

        // Emit deduplicated missing-glyph warnings (never silent `?`).
        let missing = std::mem::take(&mut self.warned_missing_glyphs);
        for (family, chars) in missing {
            let sample: String = chars.iter().take(12).copied().collect();
            let more = chars.len().saturating_sub(12);
            let suffix = if more > 0 {
                format!(" (+{more} more)")
            } else {
                String::new()
            };
            self.warnings.push(format!(
                "missing glyphs in '{family}' (no local fallback font found for: '{sample}'{suffix})"
            ));
        }

        let slots = std::mem::take(&mut self.embedded_slots);
        for slot in slots {
            let LoadedFont::Embedded {
                key,
                bytes,
                ps_name,
                is_cff,
                used_chars,
            } = slot;
            if used_chars.is_empty() {
                continue;
            }
            match subset_and_build_font(self.finalized.len(), &bytes, &ps_name, is_cff, &used_chars)
            {
                Ok(embedded) => {
                    let idx = self.finalized.len();
                    self.finalized.push(embedded);
                    self.finalized_by_key.insert(key, idx);
                }
                Err(reason) => {
                    self.warnings.push(format!(
                        "failed to subset font '{ps_name}'; falling back to Base-14: {reason}"
                    ));
                }
            }
        }
    }

    /// Measures text advance width in PDF points using exact embedded font metrics when available.
    #[must_use]
    pub fn measure_text_pt(
        &self,
        family: &str,
        weight: u32,
        style: FontStyle,
        text: &str,
        font_size_pt: f64,
        letter_spacing_pt: f64,
    ) -> f64 {
        let base = PdfFont::pick(family, weight, style);
        let primary = self.lookup_finalized_primary(family, weight, style);
        let mut width = 0.0_f64;
        let mut count = 0usize;
        for ch in text.chars() {
            count += 1;
            if let Some(font) = primary
                && let Some(&(_, adv_em)) = font.char_map.get(&ch)
            {
                width += adv_em * font_size_pt;
                continue;
            }
            if let Some(fb) = self.find_finalized_for_char(ch)
                && let Some(&(_, adv_em)) = fb.char_map.get(&ch)
            {
                width += adv_em * font_size_pt;
                continue;
            }
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            width += measure_text_pt(s, base, font_size_pt, 0.0);
        }
        #[allow(clippy::cast_precision_loss)]
        if count > 1 {
            width += (count - 1) as f64 * letter_spacing_pt;
        }
        width.max(0.0)
    }

    /// Shapes a single line into contiguous font runs (embedded subset or Base-14 fallback).
    pub fn shape_line(
        &mut self,
        family: &str,
        weight: u32,
        style: FontStyle,
        line: &str,
        font_size_pt: f64,
        letter_spacing_pt: f64,
    ) -> Vec<ShapedRun> {
        let base = PdfFont::pick(family, weight, style);
        let primary_idx = self.lookup_finalized_primary_idx(family, weight, style);
        let mut runs: Vec<ShapedRun> = Vec::new();

        for ch in line.chars() {
            let (res_name, is_embedded, piece, char_w_pt) = if let Some(idx) = primary_idx
                && let Some(&(gid, adv_em)) = self.finalized[idx].char_map.get(&ch)
            {
                (
                    self.finalized[idx].resource_name.clone(),
                    true,
                    format!("{gid:04X}"),
                    adv_em * font_size_pt,
                )
            } else if is_winansi(ch) && primary_idx.is_none() {
                self.used_base14.insert(base.resource_name().to_owned());
                let mut buf = [0u8; 4];
                let s = ch.encode_utf8(&mut buf);
                (
                    base.resource_name().to_owned(),
                    false,
                    s.to_owned(),
                    measure_text_pt(s, base, font_size_pt, 0.0),
                )
            } else if let Some(fb_idx) = self.find_finalized_idx_for_char(ch) {
                let (gid, adv_em) = self.finalized[fb_idx].char_map[&ch];
                (
                    self.finalized[fb_idx].resource_name.clone(),
                    true,
                    format!("{gid:04X}"),
                    adv_em * font_size_pt,
                )
            } else {
                self.used_base14.insert(base.resource_name().to_owned());
                let mut buf = [0u8; 4];
                let s = ch.encode_utf8(&mut buf);
                (
                    base.resource_name().to_owned(),
                    false,
                    s.to_owned(),
                    measure_text_pt(s, base, font_size_pt, 0.0),
                )
            };

            if let Some(last) = runs.last_mut()
                && last.resource_name == res_name
                && last.is_embedded == is_embedded
            {
                last.payload.push_str(&piece);
                last.width_pt += char_w_pt + letter_spacing_pt;
            } else {
                runs.push(ShapedRun {
                    resource_name: res_name,
                    is_embedded,
                    payload: piece,
                    width_pt: char_w_pt,
                });
            }
        }
        runs
    }

    fn resolve_primary(&mut self, family: &str, weight: u32, style: FontStyle) -> Option<FontKey> {
        let bold = weight >= 600;
        let italic = style == FontStyle::Italic;
        let cache_key = (family.trim().to_ascii_lowercase(), bold, italic);
        if let Some(cached) = self.resolution_cache.get(&cache_key) {
            return cached.clone();
        }

        // 1. Custom resolver callback
        if let Some(resolver) = self.font_resolver
            && let Some(bytes) = resolver(family, weight, style)
        {
            let key = FontKey::Custom(format!("{}-{weight}-{italic}", cache_key.0));
            if self.ensure_loaded_from_bytes(key.clone(), bytes) {
                self.resolution_cache.insert(cache_key, Some(key.clone()));
                return Some(key);
            }
        }

        // 2. Match CSS font-family list against extra_entries, built-in bundled fonts, then system fonts.
        let target_weight = u16::try_from(weight.clamp(100, 900)).unwrap_or(400);
        let candidates: Vec<String> = family
            .split(',')
            .map(|s| s.trim().trim_matches(['\'', '"']).to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();

        for cand in &candidates {
            if let Some(path) = pick_best_entry(&self.extra_entries, cand, target_weight, italic) {
                let key = FontKey::Path(path.clone());
                if self.ensure_loaded_from_path(key.clone(), &path) {
                    self.resolution_cache.insert(cache_key, Some(key.clone()));
                    return Some(key);
                }
            }
            if let Some(bundled) = pick_bundled_font(cand, target_weight, italic) {
                let key = FontKey::Bundled(bundled.family_lower, bundled.weight, bundled.italic);
                if self.slot_by_key.contains_key(&key) {
                    self.resolution_cache.insert(cache_key, Some(key.clone()));
                    return Some(key);
                }
                if let Some(bytes) = decompress_bundled_font(bundled)
                    && self.ensure_loaded_from_bytes(key.clone(), bytes)
                {
                    self.resolution_cache.insert(cache_key, Some(key.clone()));
                    return Some(key);
                }
            }
            if let Some(path) = pick_best_entry(system_font_index(), cand, target_weight, italic) {
                let key = FontKey::Path(path.clone());
                if self.ensure_loaded_from_path(key.clone(), &path) {
                    self.resolution_cache.insert(cache_key, Some(key.clone()));
                    return Some(key);
                }
            }
        }

        self.resolution_cache.insert(cache_key, None);
        None
    }

    fn ensure_loaded_from_path(&mut self, key: FontKey, path: &Path) -> bool {
        if self.slot_by_key.contains_key(&key) {
            return true;
        }
        let Ok(bytes) = std::fs::read(path) else {
            return false;
        };
        self.ensure_loaded_from_bytes(key, bytes)
    }

    fn ensure_loaded_from_bytes(&mut self, key: FontKey, bytes: Vec<u8>) -> bool {
        if self.slot_by_key.contains_key(&key) {
            return true;
        }
        let Ok(face) = Face::parse(&bytes, 0) else {
            return false;
        };
        let is_cff = bytes.starts_with(b"OTTO");
        let ps_name = face
            .names()
            .into_iter()
            .filter(|n| n.name_id == name_id::POST_SCRIPT_NAME)
            .find_map(|n| n.to_string())
            .or_else(|| {
                face.names()
                    .into_iter()
                    .filter(|n| n.name_id == name_id::FAMILY)
                    .find_map(|n| n.to_string())
            })
            .unwrap_or_else(|| "EmbeddedFont".to_owned())
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect::<String>();
        let ps_name = if ps_name.is_empty() {
            "EmbeddedFont".to_owned()
        } else {
            ps_name
        };
        let arc = Arc::new(bytes);
        self.loaded_bytes.insert(key.clone(), Arc::clone(&arc));
        let idx = self.embedded_slots.len();
        self.embedded_slots.push(LoadedFont::Embedded {
            key: key.clone(),
            bytes: arc,
            ps_name,
            is_cff,
            used_chars: BTreeSet::new(),
        });
        self.slot_by_key.insert(key, idx);
        true
    }

    fn font_has_glyph(&self, key: &FontKey, ch: char) -> bool {
        let Some(bytes) = self.loaded_bytes.get(key) else {
            return false;
        };
        let Ok(face) = Face::parse(bytes, 0) else {
            return false;
        };
        face.glyph_index(ch).is_some_and(|g| g.0 != 0)
    }

    fn mark_char_used(&mut self, key: &FontKey, ch: char) {
        if let Some(&idx) = self.slot_by_key.get(key)
            && let LoadedFont::Embedded { used_chars, .. } = &mut self.embedded_slots[idx]
        {
            used_chars.insert(ch);
        }
    }

    fn ensure_fallback_paths(&mut self) {
        // Prefer well-known Unicode / CJK / Emoji standalone fonts first.
        const PREFERRED: &[&str] = &[
            "noto sans cjk",
            "noto sans jp",
            "noto sans sc",
            "noto sans tc",
            "noto sans kr",
            "noto sans",
            "segoe ui emoji",
            "segoe ui symbol",
            "arial unicode",
            "malgun gothic",
            "simhei",
            "simsun",
            "dejavu sans",
            "liberation sans",
            "freesans",
            "arial",
        ];
        if self.fallback_loaded {
            return;
        }
        self.fallback_loaded = true;
        let mut seen = BTreeSet::new();
        for pref in PREFERRED {
            for entry in self.extra_entries.iter().chain(system_font_index().iter()) {
                if !entry.italic
                    && entry.weight <= 500
                    && entry.family_lower.contains(pref)
                    && seen.insert(entry.path.clone())
                {
                    self.fallback_paths.push(entry.path.clone());
                }
            }
        }
        for entry in &self.extra_entries {
            if seen.insert(entry.path.clone()) {
                self.fallback_paths.push(entry.path.clone());
            }
        }
    }

    fn find_fallback_for_char(&mut self, ch: char) -> Option<FontKey> {
        self.ensure_fallback_paths();
        // Check already-loaded fonts first.
        let loaded_keys: Vec<FontKey> = self.loaded_bytes.keys().cloned().collect();
        for key in loaded_keys {
            if self.font_has_glyph(&key, ch) {
                return Some(key);
            }
        }
        // Probe preferred fallback font files lazily.
        let paths = self.fallback_paths.clone();
        for path in paths {
            let key = FontKey::Path(path.clone());
            if self.loaded_bytes.contains_key(&key) {
                continue;
            }
            if let Ok(bytes) = std::fs::read(&path)
                && let Ok(face) = Face::parse(&bytes, 0)
                && face.glyph_index(ch).is_some_and(|g| g.0 != 0)
                && self.ensure_loaded_from_bytes(key.clone(), bytes)
            {
                return Some(key);
            }
        }
        None
    }

    fn record_fallback_warning(
        &mut self,
        family: &str,
        weight: u32,
        style: FontStyle,
        base: PdfFont,
    ) {
        let key = (
            family.trim().to_ascii_lowercase(),
            weight >= 600,
            style == FontStyle::Italic,
        );
        if self.warned_fallback.insert(key) {
            self.warnings.push(format!(
                "font fallback: '{family}' not found locally; using Base-14 {}",
                base.base_font_name()
            ));
        }
    }

    fn lookup_finalized_primary_idx(
        &self,
        family: &str,
        weight: u32,
        style: FontStyle,
    ) -> Option<usize> {
        let key = (
            family.trim().to_ascii_lowercase(),
            weight >= 600,
            style == FontStyle::Italic,
        );
        let font_key = self.resolution_cache.get(&key)?.as_ref()?;
        self.finalized_by_key.get(font_key).copied()
    }

    fn lookup_finalized_primary(
        &self,
        family: &str,
        weight: u32,
        style: FontStyle,
    ) -> Option<&EmbeddedPdfFont> {
        let idx = self.lookup_finalized_primary_idx(family, weight, style)?;
        self.finalized.get(idx)
    }

    fn find_finalized_idx_for_char(&self, ch: char) -> Option<usize> {
        self.finalized
            .iter()
            .position(|f| f.char_map.contains_key(&ch))
    }

    fn find_finalized_for_char(&self, ch: char) -> Option<&EmbeddedPdfFont> {
        self.finalized.iter().find(|f| f.char_map.contains_key(&ch))
    }
}

fn pick_best_entry(
    entries: &[FontEntry],
    family_lower: &str,
    target_weight: u16,
    target_italic: bool,
) -> Option<PathBuf> {
    entries
        .iter()
        .filter(|e| e.family_lower == family_lower)
        .min_by_key(|e| {
            let italic_penalty = i32::from(e.italic != target_italic) * 1000;
            let weight_diff = (i32::from(e.weight) - i32::from(target_weight)).abs();
            italic_penalty + weight_diff
        })
        .map(|e| e.path.clone())
}

fn subset_and_build_font(
    slot_idx: usize,
    raw_bytes: &[u8],
    ps_name: &str,
    is_cff: bool,
    used_chars: &BTreeSet<char>,
) -> Result<EmbeddedPdfFont, String> {
    let face = Face::parse(raw_bytes, 0).map_err(|e| format!("parse error: {e}"))?;
    let units_per_em = f64::from(face.units_per_em().max(1));
    let scale = 1000.0 / units_per_em;

    let mut remapper = GlyphRemapper::new();
    // Always keep glyph 0 (.notdef).
    let _ = remapper.remap(0);

    let mut char_to_old_gid = Vec::new();
    for &ch in used_chars {
        if let Some(gid) = face.glyph_index(ch)
            && gid.0 != 0
        {
            let _ = remapper.remap(gid.0);
            char_to_old_gid.push((ch, gid));
        }
    }

    let subset_raw =
        subsetter::subset(raw_bytes, 0, &remapper).map_err(|e| format!("subset error: {e}"))?;

    let mut widths = BTreeMap::new();
    let mut to_unicode = BTreeMap::new();
    let mut char_map = HashMap::new();
    if let Some(notdef_adv) = face.glyph_hor_advance(ttf_parser::GlyphId(0)) {
        widths.insert(0, f64::from(notdef_adv) * scale);
    }

    for (ch, old_gid) in char_to_old_gid {
        if let Some(new_gid) = remapper.get(old_gid.0) {
            let adv_units = face.glyph_hor_advance(old_gid).unwrap_or(0);
            let adv_em = f64::from(adv_units) / units_per_em;
            widths.insert(new_gid, f64::from(adv_units) * scale);
            to_unicode.insert(new_gid, ch);
            char_map.insert(ch, (new_gid, adv_em));
        }
    }

    let bbox_rect = face.global_bounding_box();
    #[allow(clippy::cast_possible_truncation)]
    let bbox = [
        (f64::from(bbox_rect.x_min) * scale).round() as i32,
        (f64::from(bbox_rect.y_min) * scale).round() as i32,
        (f64::from(bbox_rect.x_max) * scale).round() as i32,
        (f64::from(bbox_rect.y_max) * scale).round() as i32,
    ];
    #[allow(clippy::cast_possible_truncation)]
    let ascent = (f64::from(face.ascender()) * scale).round() as i32;
    #[allow(clippy::cast_possible_truncation)]
    let descent = (f64::from(face.descender()) * scale).round() as i32;
    #[allow(clippy::cast_possible_truncation)]
    let cap_height = face
        .capital_height()
        .map_or(ascent, |h| (f64::from(h) * scale).round() as i32);
    let italic_angle = face.italic_angle();
    let mut flags = 32u32; // Nonsymbolic
    if face.is_monospaced() {
        flags |= 1;
    }
    if face.is_italic() || face.is_oblique() {
        flags |= 64;
    }
    let stem_v = if face.weight().to_number() >= 600 {
        120
    } else {
        80
    };

    let tag = subset_tag(slot_idx);
    let base_font_name = format!("{tag}+{ps_name}");
    let resource_name = format!("E{slot_idx}");
    let subset_data = deflate_level9(&subset_raw);

    Ok(EmbeddedPdfFont {
        resource_name,
        base_font_name,
        is_cff,
        subset_data,
        bbox,
        ascent,
        descent,
        cap_height,
        italic_angle,
        flags,
        stem_v,
        widths,
        to_unicode,
        char_map,
    })
}

/// Deterministic 6-letter uppercase subset tag required by PDF 1.4 spec (e.g. `AAAAAA+Font`).
fn subset_tag(index: usize) -> String {
    let mut n = index;
    let mut chars = ['A'; 6];
    for slot in chars.iter_mut().rev() {
        let digit = u8::try_from(n % 26).unwrap_or(0);
        *slot = (b'A' + digit) as char;
        n /= 26;
    }
    chars.iter().collect()
}

/// Builds a PDF `ToUnicode` CMap stream for an embedded subset font (enables copy/paste & search).
pub fn build_tounicode_cmap(to_unicode: &BTreeMap<u16, char>) -> Vec<u8> {
    let mut out = String::from(
        "/CIDInit /ProcSet findresource begin\n\
         12 dict begin\n\
         begincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n\
         /CMapType 2 def\n\
         1 begincodespacerange\n\
         <0000> <FFFF>\n\
         endcodespacerange\n",
    );
    let entries: Vec<(u16, char)> = to_unicode.iter().map(|(&g, &c)| (g, c)).collect();
    for chunk in entries.chunks(100) {
        use std::fmt::Write as _;
        let _ = writeln!(out, "{} beginbfchar", chunk.len());
        for &(gid, ch) in chunk {
            let mut u16_buf = [0u16; 2];
            let encoded = ch.encode_utf16(&mut u16_buf);
            let mut hex = String::with_capacity(encoded.len() * 4);
            for u in encoded {
                let _ = write!(hex, "{u:04X}");
            }
            let _ = writeln!(out, "<{gid:04X}> <{hex}>");
        }
        out.push_str("endbfchar\n");
    }
    out.push_str(
        "endcmap\n\
         CMapName currentdict /CMap defineresource pop\n\
         end\n\
         end\n",
    );
    out.into_bytes()
}
