//! Static HTML & Website exporter.
//! Ported from Electron v1.20.0:
//! - `packages/formats/src/export/html.ts`
//! - `packages/formats/src/export/website.ts`
//! - `apps/desktop/src/main/website.ts`
//!
//! Keeps output fidelity close to Electron:
//! - Auto-layout frames become Flexbox (or CSS Grid when `wrap > 0`).
//! - Frames sharing a base name at different widths (`Home` 1440 + `Home Mobile` 390) merge into
//!   one responsive HTML page with midpoint media queries.
//! - Non-HTML shapes (`polygon`, `path`, `connector`) export as inline `<svg>`.
//! - Document variables bound to node properties export as CSS custom properties (`var(--token)`).
//! - Layers with `meta.href` export as `<a href="...">` with strict scheme sanitization
//!   (rejecting `javascript:`, `vbscript:`, `data:`).
//! - Writes strictly inside the chosen target directory (no path traversal) and can package `.zip`.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fmt::Write as _,
    fs,
    io::{Cursor, Write},
    path::{Component, Path, PathBuf},
};

use archa_core::Id;
use archa_models::{
    Align, Color, Document, Effect, FontStyle, ImageFit, Justify, Layout, Node, Paint, PaintFit,
    SizingMode, StrokeAlign, TextAlign, TextEffectKind, TextNode, TextSizing,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{ImageFormat, imageops::FilterType};
use serde::{Deserialize, Serialize};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::color::oklch_to_rgba;
use crate::{AssetResolver, ExportError, ExportJob, ExportPhase, ExportProgress, Result, svg};

const MAX_IMAGE_SIDE: u32 = 4096;
const JPEG_QUALITY: u8 = 82;

const SYSTEM_FONTS: &[&str] = &[
    "segoe ui",
    "georgia",
    "times new roman",
    "arial",
    "consolas",
    "courier new",
    "trebuchet ms",
    "verdana",
    "system-ui",
    "helvetica",
];

const VARIANT_WORDS: &[&str] = &[
    "desktop", "laptop", "tablet", "ipad", "mobile", "phone", "iphone", "android", "small",
    "medium", "large", "xl", "lg", "md", "sm", "xs",
];

const FIT_SCRIPT: &str = r"<script>
(function () {
  function fit() {
    document.querySelectorAll('[data-archa-width]').forEach(function (el) {
      if (el.offsetParent === null && getComputedStyle(el).display === 'none') return;
      var w = Number(el.getAttribute('data-archa-width'));
      var z = Math.min(1, document.documentElement.clientWidth / w);
      el.style.zoom = z < 0.999 ? String(z) : '';
    });
  }
  fit();
  addEventListener('resize', fit);
})();
</script>";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportFile {
    pub path: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebsiteVariant {
    pub id: Id,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub min_width: u32,
    pub max_width: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebsitePage {
    pub file: String,
    pub title: String,
    pub variants: Vec<WebsiteVariant>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebsiteAsset {
    pub src: String,
    pub path: String,
    pub max_width: u32,
    pub max_height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebsiteFont {
    pub family: String,
    pub weights: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebsiteExport {
    pub files: Vec<ExportFile>,
    pub pages: Vec<WebsitePage>,
    pub assets: Vec<WebsiteAsset>,
    pub fonts: Vec<WebsiteFont>,
    pub google_css: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct WebsiteWriteOptions {
    #[serde(default = "default_true")]
    pub optimize_images: bool,
    #[serde(default)]
    pub zip: bool,
}

impl Default for WebsiteWriteOptions {
    fn default() -> Self {
        Self {
            optimize_images: true,
            zip: false,
        }
    }
}

const fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct WebsiteWriteOutcome {
    pub dir: String,
    pub index: String,
    pub zip: Option<String>,
    pub files: u32,
    pub bytes: u64,
    pub saved_bytes: u64,
    pub warnings: Vec<String>,
}

type Decl = (String, String);

struct El {
    tag: String,
    cls: String,
    attrs: String,
    style: Vec<Decl>,
    children: Vec<El>,
    text: Option<String>,
    html: Option<String>,
    raw: Option<String>,
}

#[derive(Default)]
struct State {
    fonts: BTreeMap<String, BTreeSet<u32>>,
    used: HashMap<String, usize>,
    tokens: Vec<(String, String)>,
    token_seen: HashSet<String>,
}

impl State {
    fn class_name(&mut self, name: &str) -> String {
        let s = slug(name);
        let base = if s.starts_with(|c: char| c.is_ascii_lowercase()) {
            s
        } else {
            format!("n-{s}")
        };
        let count = self.used.entry(base.clone()).or_insert(0);
        *count += 1;
        if *count == 1 {
            base
        } else {
            format!("{base}-{count}")
        }
    }

    fn font(&mut self, family: &str, weight: u32) {
        self.fonts
            .entry(family.to_owned())
            .or_default()
            .insert(weight);
    }

    fn record_token(&mut self, name: &str, literal: &str) -> String {
        let var_name = format!("--{}", slug(name));
        if self.token_seen.insert(var_name.clone()) {
            self.tokens.push((var_name.clone(), literal.to_owned()));
        }
        format!("var({var_name})")
    }

    fn root_vars(&self) -> Option<String> {
        if self.tokens.is_empty() {
            return None;
        }
        let mut out = String::from(":root {\n");
        for (k, v) in &self.tokens {
            let _ = writeln!(out, "  {k}: {v};");
        }
        out.push('}');
        Some(out)
    }

    fn web_fonts(&self) -> Vec<WebsiteFont> {
        self.fonts
            .iter()
            .filter(|(family, _)| !SYSTEM_FONTS.contains(&family.to_ascii_lowercase().as_str()))
            .map(|(family, weights)| WebsiteFont {
                family: family.clone(),
                weights: weights.iter().copied().collect(),
            })
            .collect()
    }
}

/// HTML attribute/text escaping matching Electron `esc`.
#[must_use]
pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Escapes a font-family name for use inside single-quoted CSS (`font-family: '...'`).
fn escape_css_font_family(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '\n' | '\r' | '\0' => {}
            other if other.is_control() => {}
            other => out.push(other),
        }
    }
    out
}

/// Escapes a URL/path for use inside a double-quoted CSS `url("...")` token.
fn escape_css_url(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' | '\r' | '\0' => {}
            other if other.is_control() => {}
            other => out.push(other),
        }
    }
    out
}

/// Replaces renamed asset paths ONLY inside `src="..."`, `url("...")`, or `url('...')`
/// contexts so arbitrary user text content is never altered.
fn replace_asset_refs(text: &str, from: &str, to: &str) -> String {
    let mut out = text.to_owned();
    for (prefix, suffix) in [("src=\"", "\""), ("url(\"", "\")"), ("url('", "')")] {
        let needle = format!("{prefix}{from}{suffix}");
        let replacement = format!("{prefix}{to}{suffix}");
        if out.contains(&needle) {
            out = out.replace(&needle, &replacement);
        }
    }
    // Also handle CSS-escaped quotes inside HTML style contexts if ever emitted.
    let needle_css = format!("url(\\\"{from}\\\")");
    let repl_css = format!("url(\\\"{to}\\\")");
    if out.contains(&needle_css) {
        out = out.replace(&needle_css, &repl_css);
    }
    out
}

/// Returns true if `path` is a filesystem root such as `/` or `D:\`.
#[must_use]
pub fn is_filesystem_root(path: &Path) -> bool {
    path.parent().is_none()
}

/// Resolves `<picked>/<slug(site_name)>` like Electron `startWebsiteExport`, ensuring exports
/// never clobber files in the picked directory or create `Desktop.zip` / `D:.zip`.
#[must_use]
pub fn resolve_website_output_dir(picked_dir: &Path, site_name: &str) -> PathBuf {
    picked_dir.join(slug(site_name))
}
/// URL/identifier slug matching Electron `slug`.
#[must_use]
pub fn slug(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_dash = true;
    for ch in s.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "export".to_owned()
    } else {
        out
    }
}

fn px(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if (r.fract()).abs() < f64::EPSILON {
        #[allow(clippy::cast_possible_truncation)]
        let int_px = r as i64;
        format!("{int_px}px")
    } else {
        let mut s = format!("{r:.2}");
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        format!("{s}px")
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]
fn hex_with_alpha(c: Color) -> String {
    let rgba = oklch_to_rgba(c);
    let r = (rgba[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgba[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgba[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = (rgba[3].clamp(0.0, 1.0) * 255.0).round() as u8;
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

fn pct(v: f64) -> String {
    let r = (v * 10000.0).round() / 100.0;
    let mut s = format!("{r:.2}");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    format!("{s}%")
}

/// Sanitizes an `<a href="...">` URL exported from `meta.href`.
/// Allows `http:`, `https:`, `mailto:`, `tel:`, relative paths, and `#fragments`.
/// Rejects `javascript:`, `vbscript:`, `data:`, and control characters.
#[must_use]
pub fn sanitize_href(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    if trimmed.starts_with('#') || trimmed.starts_with('/') && !trimmed.starts_with("//") {
        return Some(trimmed.to_owned());
    }
    if trimmed.starts_with("./") || trimmed.starts_with("../") {
        return Some(trimmed.to_owned());
    }
    if let Some((scheme, _)) = trimmed.split_once(':') {
        let valid_scheme = !scheme.is_empty()
            && scheme.as_bytes()[0].is_ascii_alphabetic()
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'));
        if valid_scheme {
            let lower = scheme.to_ascii_lowercase();
            return match lower.as_str() {
                "http" | "https" | "mailto" | "tel" => Some(trimmed.to_owned()),
                _ => None,
            };
        }
    }
    // Plain relative path without scheme (e.g. `about.html`).
    Some(trimmed.to_owned())
}

/// Sanitizes an `<iframe src="...">` URL exported from an `Embed` node.
/// Allows only `http:` and `https:`.
#[must_use]
pub fn sanitize_embed_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        Some(trimmed.to_owned())
    } else {
        None
    }
}

fn is_variant_sep(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '-' | '—' | '–' | '_' | '·' | '|' | '/' | '(' | ')' | '[' | ']'
        )
}

fn strip_one_variant_suffix(input: &str) -> &str {
    let trimmed = input
        .trim_end_matches(|c: char| c.is_whitespace() || c == ')' || c == ']')
        .trim_end();
    let lower = trimmed.to_ascii_lowercase();
    for word in VARIANT_WORDS {
        if let Some(stem) = lower.strip_suffix(word)
            && stem.chars().last().is_some_and(is_variant_sep)
        {
            return trimmed[..stem.len()].trim_end_matches(is_variant_sep);
        }
    }
    // Strip trailing `@?\d{3,4}(px|w)?`.
    let bytes = lower.as_bytes();
    let mut end = bytes.len();
    if lower.ends_with("px") {
        end -= 2;
    } else if lower.ends_with('w') {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && bytes[start - 1].is_ascii_digit() {
        start -= 1;
    }
    let digits = end - start;
    if (3..=4).contains(&digits) && start > 0 {
        let mut sep_start = start;
        if bytes[sep_start - 1] == b'@' {
            sep_start -= 1;
        }
        if sep_start == 0 {
            return trimmed;
        }
        let prefix = &trimmed[..sep_start];
        if prefix.chars().last().is_some_and(is_variant_sep) {
            return prefix.trim_end_matches(is_variant_sep);
        }
    }
    trimmed
}

/// `"Home — Mobile 390"` -> `"home"`: the name frames of one responsive page share.
#[must_use]
pub fn page_base_name(name: &str) -> String {
    let mut cur = name.trim().to_owned();
    for _ in 0..4 {
        let next = strip_one_variant_suffix(&cur).to_owned();
        if next == cur {
            break;
        }
        cur = next;
    }
    let effective = if cur.is_empty() { name } else { cur.as_str() };
    effective
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn page_display_title(name: &str) -> String {
    let mut cur = name.trim().to_owned();
    for _ in 0..4 {
        let next = strip_one_variant_suffix(&cur).to_owned();
        if next == cur {
            break;
        }
        cur = next;
    }
    let trimmed = cur.trim();
    if trimmed.is_empty() {
        name.trim().to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Groups frames in reading order into responsive pages (widest frame first; midpoint media queries).
pub fn website_pages(doc: &Document, ids: &[Id]) -> Result<Vec<WebsitePage>> {
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<&Node>> = HashMap::new();
    for id in ids {
        let node = doc
            .node(id)
            .ok_or_else(|| ExportError::NodeNotFound(id.to_string()))?;
        let key = page_base_name(&node.base().name);
        if !groups.contains_key(&key) {
            order.push(key.clone());
        }
        groups.entry(key).or_default().push(node);
    }

    let mut used = HashSet::new();
    let mut pages = Vec::with_capacity(order.len());
    for (gi, key) in order.into_iter().enumerate() {
        let mut frames = groups.remove(&key).unwrap_or_default();
        frames.sort_by(|a, b| b.base().width.total_cmp(&a.base().width));

        // Keep distinct widths only (two frames of the same width are not breakpoints of each other).
        let mut distinct: Vec<&Node> = Vec::new();
        for f in frames {
            if distinct
                .last()
                .is_none_or(|prev| f.base().width < prev.base().width - 1.0)
            {
                distinct.push(f);
            }
        }
        let first = distinct[0];
        let title = page_display_title(&first.base().name);
        let base_slug = slug(&title);
        let mut file = if gi == 0 {
            "index.html".to_owned()
        } else if base_slug == "index" {
            "page.html".to_owned()
        } else {
            format!("{base_slug}.html")
        };
        let mut k = 2_u32;
        while used.contains(&file) {
            file = format!("{base_slug}-{k}.html");
            k += 1;
        }
        used.insert(file.clone());

        let mut variants = Vec::with_capacity(distinct.len());
        for (i, f) in distinct.iter().enumerate() {
            let b = f.base();
            let wider = i.checked_sub(1).and_then(|j| distinct.get(j));
            let narrower = distinct.get(i + 1);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let min_width = narrower.map_or(0, |n| {
                f64::midpoint(b.width, n.base().width).round().max(0.0) as u32
            });
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let max_width = wider.map(|w| {
                (f64::midpoint(b.width, w.base().width).round().max(1.0) as u32).saturating_sub(1)
            });
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            variants.push(WebsiteVariant {
                id: b.id.clone(),
                name: b.name.clone(),
                width: b.width.round().max(1.0) as u32,
                height: b.height.round().max(1.0) as u32,
                min_width,
                max_width,
            });
        }
        pages.push(WebsitePage {
            file,
            title,
            variants,
        });
    }
    Ok(pages)
}

/// Returns the HTML + CSS files for a single node (`exportHtml` with `style: 'css'`).
pub fn export_html(
    doc: &Document,
    node_id: &Id,
    name: Option<&str>,
    inline_assets: bool,
) -> Result<Vec<ExportFile>> {
    let root = doc
        .node(node_id)
        .ok_or_else(|| ExportError::NodeNotFound(node_id.to_string()))?;
    let stem = name.map_or_else(
        || slug(&root.base().name),
        |s| {
            s.chars()
                .map(|c| match c {
                    '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
                    other => other,
                })
                .collect()
        },
    );
    let mut state = State::default();
    let mut assets: BTreeMap<String, ExportFile> = BTreeMap::new();
    let mut map_asset = |src: &str, _node: &Node| -> String {
        if inline_assets {
            return src.to_owned();
        }
        map_data_url(src, &format!("{stem}-assets"), &mut assets)
    };
    let tree = build_node(doc, &mut state, root, None, &mut map_asset)
        .ok_or_else(|| ExportError::Encode(format!("\"{}\" is hidden", root.base().name)))?;
    let head = head_for(&root.base().name, &state);
    let body = print_el(&tree, 1);
    let rules = css_rules(&state, &[&tree]);

    let html = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n  {}\n  <link rel=\"stylesheet\" href=\"{stem}.css\">\n</head>\n<body>\n{body}\n</body>\n</html>\n",
        head.join("\n  ")
    );
    let mut files = vec![
        ExportFile {
            path: format!("{stem}.html"),
            data: html.into_bytes(),
        },
        ExportFile {
            path: format!("{stem}.css"),
            data: format!("{}\n", rules.join("\n\n")).into_bytes(),
        },
    ];
    files.extend(assets.into_values());
    Ok(files)
}

/// Builds a full static multi-page responsive website from the given frame IDs.
#[allow(clippy::too_many_lines)]
pub fn export_website(
    doc: &Document,
    ids: &[Id],
    site_name: &str,
    asset_path: impl Fn(&str) -> Option<String>,
) -> Result<WebsiteExport> {
    struct BuiltPage {
        page: WebsitePage,
        trees: Vec<(WebsiteVariant, El, Option<String>)>,
    }

    if ids.is_empty() {
        return Err(ExportError::EmptyDocument);
    }
    let pages = website_pages(doc, ids)?;
    let mut state = State::default();
    let mut assets: BTreeMap<String, WebsiteAsset> = BTreeMap::new();

    let mut built_pages = Vec::with_capacity(pages.len());
    for page in &pages {
        let mut trees = Vec::with_capacity(page.variants.len());
        for v in &page.variants {
            let node = doc
                .node(&v.id)
                .ok_or_else(|| ExportError::NodeNotFound(v.id.to_string()))?;
            let mut map_asset = |src: &str, owner: &Node| -> String {
                let Some(path) = asset_path(src) else {
                    return src.to_owned();
                };
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let nw = owner.base().width.ceil().max(1.0) as u32;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let nh = owner.base().height.ceil().max(1.0) as u32;
                let entry = assets
                    .entry(src.to_owned())
                    .or_insert_with(|| WebsiteAsset {
                        src: src.to_owned(),
                        path: path.clone(),
                        max_width: 0,
                        max_height: 0,
                    });
                entry.max_width = entry.max_width.max(nw);
                entry.max_height = entry.max_height.max(nh);
                path
            };
            let mut tree =
                build_node(doc, &mut state, node, None, &mut map_asset).ok_or_else(|| {
                    ExportError::Encode(format!(
                        "\"{}\" is hidden — nothing to export",
                        node.base().name
                    ))
                })?;
            let _ = write!(tree.attrs, " data-archa-width=\"{}\"", v.width);
            let ground = ground_of(node);
            trees.push((v.clone(), tree, ground));
        }
        built_pages.push(BuiltPage {
            page: page.clone(),
            trees,
        });
    }

    let all_tree_refs: Vec<&El> = built_pages
        .iter()
        .flat_map(|p| p.trees.iter().map(|(_, t, _)| t))
        .collect();
    let mut rules = css_rules(&state, &all_tree_refs);
    rules.push("html, body { margin: 0; }".to_owned());
    rules.push("body { overflow-x: hidden; }".to_owned());
    rules.push("[data-archa-width] { margin: 0 auto; }".to_owned());
    rules.push(".archa-page a { color: inherit; text-decoration: inherit; }".to_owned());

    for bp in &built_pages {
        if bp.trees.len() < 2 {
            continue;
        }
        for (v, tree, _) in &bp.trees {
            let mut parts = Vec::new();
            if v.min_width > 0 {
                parts.push(format!("(min-width: {}px)", v.min_width));
            }
            if let Some(max_w) = v.max_width {
                parts.push(format!("(max-width: {max_w}px)"));
            }
            let query = parts.join(" and ");
            rules.push(format!(".{} {{ display: none; }}", tree.cls));
            rules.push(format!(
                "@media {query} {{\n  .{} {{ display: block; }}\n}}",
                tree.cls
            ));
        }
    }

    let mut files = Vec::with_capacity(built_pages.len() + 1);
    files.push(ExportFile {
        path: "styles.css".to_owned(),
        data: format!("{}\n", rules.join("\n\n")).into_bytes(),
    });

    let fonts = state.web_fonts();
    let google_css = if fonts.is_empty() {
        None
    } else {
        let families = fonts
            .iter()
            .map(|f| {
                let name = encode_query_component(&f.family);
                let weights = f
                    .weights
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(";");
                format!("family={name}:wght@{weights}")
            })
            .collect::<Vec<_>>()
            .join("&");
        Some(format!(
            "https://fonts.googleapis.com/css2?{families}&display=swap"
        ))
    };

    let page_count = built_pages.len();
    for bp in built_pages {
        let ground = bp.trees.first().and_then(|(_, _, g)| g.as_deref());
        let title = if bp.page.title == site_name || page_count == 1 {
            bp.page.title.clone()
        } else {
            format!("{} · {site_name}", bp.page.title)
        };
        let mut head = vec![
            "<meta charset=\"utf-8\">".to_owned(),
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">".to_owned(),
            format!("<title>{}</title>", esc(&title)),
        ];
        if !fonts.is_empty() {
            head.push("<link rel=\"stylesheet\" href=\"assets/fonts.css\">".to_owned());
        }
        head.push("<link rel=\"stylesheet\" href=\"styles.css\">".to_owned());
        if let Some(bg) = ground {
            head.push(format!("<style>body {{ background: {bg}; }}</style>"));
        }
        let body = bp
            .trees
            .iter()
            .map(|(_, t, _)| print_el(t, 1))
            .collect::<Vec<_>>()
            .join("\n");
        let html = format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n  {}\n</head>\n<body>\n<main class=\"archa-page\">\n{body}\n</main>\n{FIT_SCRIPT}\n</body>\n</html>\n",
            head.join("\n  ")
        );
        files.push(ExportFile {
            path: bp.page.file,
            data: html.into_bytes(),
        });
    }

    Ok(WebsiteExport {
        files,
        pages,
        assets: assets.into_values().collect(),
        fonts,
        google_css,
    })
}

/// Validates that `rel` stays strictly inside `root` (no `..`, no absolute paths, no prefixes).
fn safe_join_inside(root: &Path, rel: &str) -> Result<PathBuf> {
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return Err(ExportError::Encode(format!(
            "refusing to write outside export folder: {rel}"
        )));
    }
    let mut joined = root.to_path_buf();
    for comp in rel_path.components() {
        match comp {
            Component::Normal(seg) => joined.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(ExportError::Encode(format!(
                    "refusing to write outside export folder: {rel}"
                )));
            }
        }
    }
    Ok(joined)
}

/// Writes a [`WebsiteExport`] to `out_dir`, resolving/optimizing assets and optionally creating `<out_dir>.zip`.
#[allow(clippy::too_many_lines)]
pub fn write_website_to_dir(
    site: &WebsiteExport,
    out_dir: &Path,
    options: &WebsiteWriteOptions,
    asset_resolver: Option<AssetResolver<'_>>,
    job: &ExportJob,
    on_progress: &mut dyn FnMut(ExportProgress),
) -> Result<WebsiteWriteOutcome> {
    fs::create_dir_all(out_dir).map_err(|e| ExportError::Io {
        path: out_dir.display().to_string(),
        reason: e.to_string(),
    })?;

    let mut written: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut renames: Vec<(String, String)> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut saved_bytes: u64 = 0;

    let asset_total = site.assets.len();
    for (idx, asset) in site.assets.iter().enumerate() {
        job.check()?;
        let loaded = decode_data_url(&asset.src).or_else(|| {
            let resolver = asset_resolver?;
            resolver(&asset.src).ok()
        });
        match loaded {
            Some(raw) => {
                let raw_len = raw.len();
                let (data, final_path) = if options.optimize_images {
                    optimize_image(&raw, &asset.path, asset.max_width, asset.max_height)
                } else {
                    (raw, asset.path.clone())
                };
                if data.len() < raw_len {
                    saved_bytes = saved_bytes.saturating_add((raw_len - data.len()) as u64);
                }
                if final_path != asset.path {
                    renames.push((asset.path.clone(), final_path.clone()));
                }
                written.insert(final_path, data);
            }
            None => {
                warnings.push(format!("missing asset: {}", asset.src));
            }
        }
        on_progress(ExportProgress::new(
            &job.id,
            ExportPhase::Images,
            u32::try_from(idx + 1).unwrap_or(u32::MAX),
            u32::try_from(asset_total.max(1)).unwrap_or(u32::MAX),
        ));
    }

    if let Some(google_css) = &site.google_css {
        let css = format!("@import url(\"{google_css}\");\n");
        written.insert("assets/fonts.css".to_owned(), css.into_bytes());
    }

    for file in &site.files {
        let mut content = file.data.clone();
        if !renames.is_empty()
            && let Ok(mut text) = String::from_utf8(content.clone())
        {
            for (from, to) in &renames {
                text = replace_asset_refs(&text, from, to);
            }
            content = text.into_bytes();
        }
        written.insert(file.path.clone(), content);
    }

    job.check()?;
    let mut total_bytes: u64 = 0;
    let total_files = written.len();
    for (i, (rel, data)) in written.iter().enumerate() {
        let target = safe_join_inside(out_dir, rel)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| ExportError::Io {
                path: parent.display().to_string(),
                reason: e.to_string(),
            })?;
        }
        fs::write(&target, data).map_err(|e| ExportError::Io {
            path: target.display().to_string(),
            reason: e.to_string(),
        })?;
        total_bytes = total_bytes.saturating_add(data.len() as u64);
        on_progress(ExportProgress::new(
            &job.id,
            ExportPhase::Page,
            u32::try_from(i + 1).unwrap_or(u32::MAX),
            u32::try_from(total_files.max(1)).unwrap_or(u32::MAX),
        ));
    }

    let zip_path = if options.zip {
        job.check()?;
        if is_filesystem_root(out_dir) {
            return Err(ExportError::Encode(
                "refusing to write zip beside a filesystem root".to_owned(),
            ));
        }
        let trimmed = out_dir.display().to_string();
        let trimmed = trimmed.trim_end_matches(['/', '\\']);
        let zip_file = PathBuf::from(format!("{trimmed}.zip"));
        write_zip(&zip_file, &written)?;
        Some(zip_file.display().to_string())
    } else {
        None
    };

    on_progress(ExportProgress::new(&job.id, ExportPhase::Finish, 1, 1));
    let index_name = site
        .files
        .iter()
        .find(|f| f.path == "index.html")
        .or_else(|| site.files.first())
        .map_or("index.html", |f| f.path.as_str());
    Ok(WebsiteWriteOutcome {
        dir: out_dir.display().to_string(),
        index: out_dir.join(index_name).display().to_string(),
        zip: zip_path,
        files: u32::try_from(written.len()).unwrap_or(u32::MAX),
        bytes: total_bytes,
        saved_bytes,
        warnings,
    })
}

/// Writes `files` (paths relative to `dir`) strictly inside `dir`, creating folders as needed.
/// Returns the absolute paths written, in order.
///
/// # Errors
/// Fails when a path would leave `dir` or a file cannot be written.
pub fn write_files_inside(dir: &Path, files: &[ExportFile]) -> Result<Vec<String>> {
    let mut written = Vec::with_capacity(files.len());
    for file in files {
        let target = safe_join_inside(dir, &file.path)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| ExportError::Io {
                path: parent.display().to_string(),
                reason: e.to_string(),
            })?;
        }
        fs::write(&target, &file.data).map_err(|e| ExportError::Io {
            path: target.display().to_string(),
            reason: e.to_string(),
        })?;
        written.push(target.display().to_string());
    }
    Ok(written)
}

fn write_zip(out: &Path, entries: &BTreeMap<String, Vec<u8>>) -> Result<()> {
    let io = |e: std::io::Error| ExportError::Io {
        path: out.display().to_string(),
        reason: e.to_string(),
    };
    let file = fs::File::create(out).map_err(io)?;
    let mut writer = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (rel, data) in entries {
        writer.start_file(rel, opts).map_err(|e| ExportError::Io {
            path: out.display().to_string(),
            reason: e.to_string(),
        })?;
        writer.write_all(data).map_err(io)?;
    }
    writer.finish().map_err(|e| ExportError::Io {
        path: out.display().to_string(),
        reason: e.to_string(),
    })?;
    Ok(())
}

/// Resizes raster images to at most `2 * shown` (capped at 4096) and re-encodes opaque ones as JPEG
/// when that saves bytes (matching Electron `optimizeImage`).
fn optimize_image(raw: &[u8], path: &str, max_width: u32, max_height: u32) -> (Vec<u8>, String) {
    let ext_eq = |name: &str| {
        Path::new(path)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(name))
    };
    let is_raster = ext_eq("png") || ext_eq("jpg") || ext_eq("jpeg") || ext_eq("webp");
    if !is_raster {
        return (raw.to_vec(), path.to_owned());
    }
    let Ok(reader) = image::ImageReader::new(Cursor::new(raw)).with_guessed_format() else {
        return (raw.to_vec(), path.to_owned());
    };
    let mut reader = reader;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let Ok(img) = reader.decode() else {
        return (raw.to_vec(), path.to_owned());
    };
    let (w, h) = (img.width().max(1), img.height().max(1));
    let limit_w = max_width.saturating_mul(2).clamp(1, MAX_IMAGE_SIDE);
    let limit_h = max_height.saturating_mul(2).clamp(1, MAX_IMAGE_SIDE);
    let kw = f64::from(limit_w) / f64::from(w);
    let kh = f64::from(limit_h) / f64::from(h);
    let k = 1.0_f64.min(kw).min(kh);
    let resized = if k < 0.98 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let nw = (f64::from(w) * k).round().max(1.0) as u32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let nh = (f64::from(h) * k).round().max(1.0) as u32;
        img.resize_exact(nw, nh, FilterType::Lanczos3)
    } else {
        img
    };

    let mut best: Option<(Vec<u8>, String)> = None;
    let rgba = resized.to_rgba8();
    let is_opaque = rgba
        .pixels()
        .step_by(if rgba.len() > 16_000_000 { 16 } else { 4 })
        .all(|p| p[3] == 255);
    if is_opaque {
        let rgb = resized.to_rgb8();
        let mut buf = Vec::new();
        let enc = jpeg_encoder::Encoder::new(&mut buf, JPEG_QUALITY);
        #[allow(clippy::cast_possible_truncation)]
        if enc
            .encode(
                rgb.as_raw(),
                rgb.width() as u16,
                rgb.height() as u16,
                jpeg_encoder::ColorType::Rgb,
            )
            .is_ok()
        {
            let jpg_path = replace_extension(path, "jpg");
            best = Some((buf, jpg_path));
        }
    }
    if ext_eq("png") {
        let mut cur = Cursor::new(Vec::new());
        if resized.write_to(&mut cur, ImageFormat::Png).is_ok() {
            let bytes = cur.into_inner();
            if best.as_ref().is_none_or(|(b, _)| bytes.len() < b.len()) {
                best = Some((bytes, path.to_owned()));
            }
        }
    }
    match best {
        Some((data, p)) if data.len() < raw.len() => (data, p),
        _ => (raw.to_vec(), path.to_owned()),
    }
}

fn replace_extension(path: &str, ext: &str) -> String {
    match path.rsplit_once('.') {
        Some((stem, _)) => format!("{stem}.{ext}"),
        None => format!("{path}.{ext}"),
    }
}

fn decode_data_url(src: &str) -> Option<Vec<u8>> {
    let rest = src.strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    if meta.ends_with(";base64") {
        STANDARD.decode(payload).ok()
    } else {
        Some(payload.as_bytes().to_vec())
    }
}

fn map_data_url(src: &str, dir: &str, assets: &mut BTreeMap<String, ExportFile>) -> String {
    if let Some(existing) = assets.get(src) {
        return existing.path.clone();
    }
    let Some(rest) = src.strip_prefix("data:") else {
        return src.to_owned();
    };
    let Some((meta, payload)) = rest.split_once(',') else {
        return src.to_owned();
    };
    let mime = meta.split(';').next().unwrap_or("application/octet-stream");
    let ext = match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/svg+xml" => "svg",
        _ => "bin",
    };
    let data = if meta.ends_with(";base64") {
        STANDARD.decode(payload).unwrap_or_default()
    } else {
        payload.as_bytes().to_vec()
    };
    let path = format!("{dir}/image-{}.{ext}", assets.len() + 1);
    assets.insert(
        src.to_owned(),
        ExportFile {
            path: path.clone(),
            data,
        },
    );
    path
}

fn encode_query_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            other => {
                let _ = write!(out, "%{other:02X}");
            }
        }
    }
    out
}

fn head_for(title: &str, st: &State) -> Vec<String> {
    let mut head = vec![
        "<meta charset=\"utf-8\">".to_owned(),
        "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">".to_owned(),
        format!("<title>{}</title>", esc(title)),
    ];
    let fonts = st.web_fonts();
    if !fonts.is_empty() {
        let families = fonts
            .iter()
            .map(|f| {
                let weights = f
                    .weights
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(";");
                format!(
                    "family={}:wght@{weights}",
                    encode_query_component(&f.family)
                )
            })
            .collect::<Vec<_>>()
            .join("&");
        head.push("<link rel=\"preconnect\" href=\"https://fonts.googleapis.com\">".to_owned());
        head.push(format!(
            "<link rel=\"stylesheet\" href=\"https://fonts.googleapis.com/css2?{families}&display=swap\">"
        ));
    }
    head
}

fn css_rules(st: &State, trees: &[&El]) -> Vec<String> {
    let mut rules = Vec::new();
    if let Some(vars) = st.root_vars() {
        rules.push(vars);
    }
    rules.push("*, *::before, *::after { box-sizing: border-box; }".to_owned());
    rules.push("body { margin: 0; }".to_owned());
    for tree in trees {
        collect_rules(tree, &mut rules);
    }
    rules
}

fn collect_rules(el: &El, rules: &mut Vec<String>) {
    if !el.style.is_empty() {
        let mut rule = format!(".{} {{\n", el.cls);
        for (prop, val) in &el.style {
            let _ = writeln!(rule, "  {prop}: {val};");
        }
        rule.push('}');
        rules.push(rule);
    }
    for child in &el.children {
        collect_rules(child, rules);
    }
}

fn ground_of(node: &Node) -> Option<String> {
    let fills = node_fills(node)?;
    match fills.iter().rev().find(|p| paint_visible(p))? {
        Paint::Solid { color, .. } => Some(hex_with_alpha(*color)),
        _ => None,
    }
}

fn node_fills(node: &Node) -> Option<&[Paint]> {
    match node {
        Node::Frame(n) => Some(&n.visual.fills),
        Node::Rect(n) => Some(&n.visual.fills),
        Node::Ellipse(n) => Some(&n.visual.fills),
        Node::Text(n) => Some(&n.visual.fills),
        Node::Polygon(n) => Some(&n.visual.fills),
        Node::Path(n) => Some(&n.visual.fills),
        Node::Image(n) => Some(&n.visual.fills),
        Node::Sticky(n) => Some(&n.visual.fills),
        Node::Page(_) | Node::Group(_) | Node::Embed(_) | Node::Connector(_) => None,
    }
}

fn node_effects(node: &Node) -> Option<&[Effect]> {
    match node {
        Node::Frame(n) => Some(&n.visual.effects),
        Node::Rect(n) => Some(&n.visual.effects),
        Node::Ellipse(n) => Some(&n.visual.effects),
        Node::Text(n) => Some(&n.visual.effects),
        Node::Polygon(n) => Some(&n.visual.effects),
        Node::Path(n) => Some(&n.visual.effects),
        Node::Image(n) => Some(&n.visual.effects),
        Node::Sticky(n) => Some(&n.visual.effects),
        Node::Page(_) | Node::Group(_) | Node::Embed(_) | Node::Connector(_) => None,
    }
}

fn node_strokes(node: &Node) -> &[archa_models::Stroke] {
    match node {
        Node::Frame(n) => &n.visual.strokes,
        Node::Rect(n) => &n.visual.strokes,
        Node::Ellipse(n) => &n.visual.strokes,
        Node::Text(n) => &n.visual.strokes,
        Node::Polygon(n) => &n.visual.strokes,
        Node::Path(n) => &n.visual.strokes,
        Node::Image(n) => &n.visual.strokes,
        Node::Sticky(n) => &n.visual.strokes,
        Node::Connector(n) => &n.strokes,
        Node::Page(_) | Node::Group(_) | Node::Embed(_) => &[],
    }
}

fn paint_visible(p: &Paint) -> bool {
    match p {
        Paint::Solid { visible, .. }
        | Paint::LinearGradient { visible, .. }
        | Paint::RadialGradient { visible, .. }
        | Paint::Image { visible, .. } => *visible,
    }
}

fn token_value(doc: &Document, st: &mut State, node: &Node, path: &str, literal: String) -> String {
    let Some(bindings) = &node.base().bindings else {
        return literal;
    };
    let Some(var_id) = bindings.get(path) else {
        return literal;
    };
    let Some(var) = doc.variables.iter().find(|v| v.id().as_str() == var_id) else {
        return literal;
    };
    let name = match var {
        archa_models::Variable::Color { name, .. }
        | archa_models::Variable::Number { name, .. }
        | archa_models::Variable::String { name, .. } => name.as_str(),
    };
    st.record_token(name, &literal)
}

#[allow(clippy::too_many_lines)]
fn build_node(
    doc: &Document,
    st: &mut State,
    n: &Node,
    parent: Option<&Node>,
    map_asset: &mut impl FnMut(&str, &Node) -> String,
) -> Option<El> {
    let b = n.base();
    if !b.visible || matches!(n, Node::Page(_)) {
        return None;
    }
    let mut el = El {
        tag: "div".to_owned(),
        cls: st.class_name(&b.name),
        attrs: String::new(),
        style: Vec::new(),
        children: Vec::new(),
        text: None,
        html: None,
        raw: None,
    };

    let flex_parent = parent.and_then(|p| match p {
        Node::Frame(f) if f.layout != Layout::None && !b.absolute => Some(f),
        _ => None,
    });
    let grid_parent = flex_parent.filter(|f| f.wrap > 0);

    if parent.is_none() {
        el.style
            .push(("position".to_owned(), "relative".to_owned()));
    } else if flex_parent.is_none() {
        el.style
            .push(("position".to_owned(), "absolute".to_owned()));
        el.style.push(("left".to_owned(), px(b.x)));
        el.style.push(("top".to_owned(), px(b.y)));
    } else if n.is_container() {
        el.style
            .push(("position".to_owned(), "relative".to_owned()));
    }

    if parent.is_some() && b.rotation.abs() > 0.001 && !matches!(n, Node::Connector(_)) {
        el.style
            .push(("rotate".to_owned(), format!("{:.2}deg", b.rotation)));
    }

    let auto_w = matches!(n, Node::Frame(f) if f.layout != Layout::None && b.sizing.horizontal == SizingMode::Hug)
        || matches!(n, Node::Text(t) if t.text_sizing == TextSizing::AutoWidth);
    let auto_h = matches!(n, Node::Frame(f) if f.layout != Layout::None && b.sizing.vertical == SizingMode::Hug)
        || matches!(n, Node::Text(t) if t.text_sizing != TextSizing::Fixed);

    for (axis_is_h, prop, dim, sizing, auto) in [
        (true, "width", b.width, b.sizing.horizontal, auto_w),
        (false, "height", b.height, b.sizing.vertical, auto_h),
    ] {
        let is_main = flex_parent.is_some_and(|fp| (fp.layout == Layout::Row) == axis_is_h);
        if grid_parent.is_some() {
            if sizing == SizingMode::Fill {
                el.style.push((
                    if axis_is_h {
                        "justify-self"
                    } else {
                        "align-self"
                    }
                    .to_owned(),
                    "stretch".to_owned(),
                ));
            } else if !auto {
                el.style.push((prop.to_owned(), px(dim)));
            }
            continue;
        }
        if flex_parent.is_some() && sizing == SizingMode::Fill {
            if is_main {
                el.style.push(("flex".to_owned(), "1 1 0".to_owned()));
                el.style.push((format!("min-{prop}"), "0".to_owned()));
            } else {
                el.style
                    .push(("align-self".to_owned(), "stretch".to_owned()));
            }
            continue;
        }
        if !auto {
            el.style.push((prop.to_owned(), px(dim)));
        }
        if is_main {
            el.style.push(("flex-shrink".to_owned(), "0".to_owned()));
        }
    }

    if b.opacity < 1.0 && !matches!(n, Node::Polygon(_) | Node::Path(_)) {
        el.style
            .push(("opacity".to_owned(), format!("{:.3}", b.opacity)));
    }

    if !matches!(n, Node::Text(_) | Node::Polygon(_) | Node::Path(_))
        && let Some(fills) = node_fills(n)
    {
        background_css(doc, st, n, fills, map_asset, &mut el.style);
    }

    let radius = match n {
        Node::Frame(f) => f.corner_radius,
        Node::Rect(r) => r.corner_radius,
        Node::Image(im) => im.corner_radius,
        Node::Embed(em) => em.corner_radius,
        Node::Ellipse(_) => -1.0,
        _ => 0.0,
    };
    if (radius - (-1.0)).abs() < f64::EPSILON {
        el.style
            .push(("border-radius".to_owned(), "50%".to_owned()));
    } else if radius > 0.0 {
        let val = token_value(doc, st, n, "cornerRadius", px(radius));
        el.style.push(("border-radius".to_owned(), val));
    }

    if !matches!(n, Node::Polygon(_) | Node::Path(_) | Node::Text(_))
        && let Some(effects) = node_effects(n)
    {
        let mut shadows = Vec::new();
        for stroke in node_strokes(n) {
            if !stroke.visible || stroke.width <= 0.0 {
                continue;
            }
            let c = hex_with_alpha(stroke.color);
            match stroke.align {
                StrokeAlign::Inside => {
                    shadows.push(format!("inset 0 0 0 {} {c}", px(stroke.width)));
                }
                StrokeAlign::Outside => {
                    shadows.push(format!("0 0 0 {} {c}", px(stroke.width)));
                }
                StrokeAlign::Center => {
                    let half = px(stroke.width / 2.0);
                    shadows.push(format!("inset 0 0 0 {half} {c}"));
                    shadows.push(format!("0 0 0 {half} {c}"));
                }
            }
        }
        for fx in effects {
            match fx {
                Effect::DropShadow(sh) if sh.visible => {
                    shadows.push(format!(
                        "{} {} {} {}",
                        px(sh.x),
                        px(sh.y),
                        px(sh.blur),
                        hex_with_alpha(sh.color)
                    ));
                }
                Effect::InnerShadow(sh) if sh.visible => {
                    shadows.push(format!(
                        "inset {} {} {} {}",
                        px(sh.x),
                        px(sh.y),
                        px(sh.blur),
                        hex_with_alpha(sh.color)
                    ));
                }
                _ => {}
            }
        }
        if !shadows.is_empty() {
            el.style.push(("box-shadow".to_owned(), shadows.join(", ")));
        }
    }

    if let Some(effects) = node_effects(n) {
        for fx in effects {
            match fx {
                Effect::LayerBlur(bl) if bl.visible && bl.radius > 0.0 => {
                    el.style
                        .push(("filter".to_owned(), format!("blur({})", px(bl.radius))));
                }
                Effect::BackgroundBlur(bl) if bl.visible && bl.radius > 0.0 => {
                    el.style.push((
                        "backdrop-filter".to_owned(),
                        format!("blur({})", px(bl.radius)),
                    ));
                }
                _ => {}
            }
        }
    }

    match n {
        Node::Frame(f) => {
            if f.layout != Layout::None && f.wrap > 0 {
                let row = f.layout == Layout::Row;
                let hug = if row {
                    b.sizing.horizontal
                } else {
                    b.sizing.vertical
                } == SizingMode::Hug;
                let tracks = format!(
                    "repeat({}, {})",
                    f.wrap,
                    if hug { "auto" } else { "minmax(0, 1fr)" }
                );
                el.style.push(("display".to_owned(), "grid".to_owned()));
                el.style.push((
                    if row {
                        "grid-template-columns"
                    } else {
                        "grid-template-rows"
                    }
                    .to_owned(),
                    tracks,
                ));
                if !row {
                    el.style
                        .push(("grid-auto-flow".to_owned(), "column".to_owned()));
                }
                let line_gap = f.line_gap.unwrap_or(f.gap);
                if f.gap > 0.0 || line_gap > 0.0 {
                    let g = token_value(doc, st, n, "gap", px(f.gap));
                    el.style
                        .push((if row { "column-gap" } else { "row-gap" }.to_owned(), g));
                    el.style.push((
                        if row { "row-gap" } else { "column-gap" }.to_owned(),
                        px(line_gap),
                    ));
                }
                push_padding(&f.padding, &mut el.style);
                let place_j = match f.justify {
                    Justify::Center => "center",
                    Justify::End => "end",
                    _ => "start",
                };
                let place_a = match f.align {
                    Align::Center => "center",
                    Align::End => "end",
                    Align::Start => "start",
                };
                el.style.push((
                    if row { "justify-items" } else { "align-items" }.to_owned(),
                    place_j.to_owned(),
                ));
                el.style.push((
                    if row { "align-items" } else { "justify-items" }.to_owned(),
                    place_a.to_owned(),
                ));
            } else if f.layout != Layout::None {
                el.style.push(("display".to_owned(), "flex".to_owned()));
                el.style.push((
                    "flex-direction".to_owned(),
                    match f.layout {
                        Layout::Row => "row",
                        Layout::Column => "column",
                        Layout::None => unreachable!(),
                    }
                    .to_owned(),
                ));
                if f.gap > 0.0 {
                    let g = token_value(doc, st, n, "gap", px(f.gap));
                    el.style.push(("gap".to_owned(), g));
                }
                push_padding(&f.padding, &mut el.style);
                el.style.push((
                    "align-items".to_owned(),
                    match f.align {
                        Align::Start => "flex-start",
                        Align::Center => "center",
                        Align::End => "flex-end",
                    }
                    .to_owned(),
                ));
                if f.justify != Justify::Start {
                    el.style.push((
                        "justify-content".to_owned(),
                        match f.justify {
                            Justify::Start => unreachable!(),
                            Justify::Center => "center",
                            Justify::End => "flex-end",
                            Justify::SpaceBetween => "space-between",
                            Justify::SpaceAround => "space-around",
                        }
                        .to_owned(),
                    ));
                }
            }
            if f.clip {
                el.style.push(("overflow".to_owned(), "hidden".to_owned()));
            }
        }
        Node::Text(t) => {
            text_style(doc, st, n, t, map_asset, &mut el.style);
            "p".clone_into(&mut el.tag);
            el.html = Some(esc(&t.text));
        }
        Node::Sticky(s) => {
            st.font("Inter", 500);
            el.style.push(("padding".to_owned(), "16px".to_owned()));
            el.style
                .push(("border-radius".to_owned(), "4px".to_owned()));
            el.style
                .push(("font-family".to_owned(), "'Inter', sans-serif".to_owned()));
            el.style.push(("font-size".to_owned(), px(s.font_size)));
            el.style.push(("font-weight".to_owned(), "500".to_owned()));
            el.style.push(("line-height".to_owned(), "1.35".to_owned()));
            el.style.push(("color".to_owned(), "#1f1f23".to_owned()));
            el.style
                .push(("white-space".to_owned(), "pre-wrap".to_owned()));
            el.text = Some(s.text.clone());
        }
        Node::Image(im) => {
            "img".clone_into(&mut el.tag);
            let resolved = map_asset(&im.src, n);
            el.attrs = format!(" src=\"{}\" alt=\"{}\"", esc(&resolved), esc(&b.name));
            el.style.push(("display".to_owned(), "block".to_owned()));
            el.style.push((
                "object-fit".to_owned(),
                match im.fit {
                    ImageFit::Fill => "fill",
                    ImageFit::Fit => "contain",
                    ImageFit::Crop => "cover",
                }
                .to_owned(),
            ));
        }
        Node::Embed(em) => {
            "iframe".clone_into(&mut el.tag);
            if let Some(safe_url) = sanitize_embed_url(&em.url) {
                el.attrs = format!(" src=\"{}\" title=\"{}\"", esc(&safe_url), esc(&b.name));
            } else {
                el.attrs = format!(" title=\"{}\"", esc(&b.name));
            }
            el.style.push(("display".to_owned(), "block".to_owned()));
            el.style.push(("border".to_owned(), "0".to_owned()));
            el.style
                .push(("background-color".to_owned(), "#ffffff".to_owned()));
        }
        Node::Polygon(_) | Node::Path(_) | Node::Connector(_) => {
            "svg".clone_into(&mut el.tag);
            let markup = svg::render_node(doc, &b.id).unwrap_or_default();
            let raw = strip_svg_open_prefix(&markup);
            el.raw = Some(raw.to_owned());
            el.style.push(("display".to_owned(), "block".to_owned()));
            el.style.push(("overflow".to_owned(), "visible".to_owned()));
        }
        Node::Group(_) | Node::Rect(_) | Node::Ellipse(_) | Node::Page(_) => {}
    }

    if n.is_container() {
        for cid in n.children() {
            if let Some(child) = doc.node(cid)
                && let Some(child_el) = build_node(doc, st, child, Some(n), map_asset)
            {
                el.children.push(child_el);
            }
        }
    }

    if let Some(href) = b.meta.get("href").and_then(serde_json::Value::as_str)
        && let Some(safe) = sanitize_href(href)
        && matches!(el.tag.as_str(), "div" | "p")
    {
        let _ = write!(el.attrs, " href=\"{}\"", esc(&safe));
        "a".clone_into(&mut el.tag);
        if !el.style.iter().any(|(k, _)| k == "display") {
            el.style.push(("display".to_owned(), "block".to_owned()));
        }
    }

    Some(el)
}

fn push_padding(p: &archa_models::Padding, s: &mut Vec<Decl>) {
    if p.top > 0.0 || p.right > 0.0 || p.bottom > 0.0 || p.left > 0.0 {
        s.push((
            "padding".to_owned(),
            format!(
                "{} {} {} {}",
                px(p.top),
                px(p.right),
                px(p.bottom),
                px(p.left)
            ),
        ));
    }
}

fn strip_svg_open_prefix(markup: &str) -> &str {
    if let Some(rest) = markup.strip_prefix("<svg ")
        && let Some(vb_idx) = rest.find("viewBox=")
    {
        // Preserve leading space before `viewBox=...` matching Electron `replace(/^<svg .../, '')`.
        return &rest[vb_idx - 1..];
    }
    ">"
}

#[allow(clippy::too_many_lines)]
fn text_style(
    doc: &Document,
    st: &mut State,
    n: &Node,
    t: &TextNode,
    map_asset: &mut impl FnMut(&str, &Node) -> String,
    s: &mut Vec<Decl>,
) {
    st.font(&t.font_family, t.font_weight);
    let lower_family = t.font_family.to_ascii_lowercase();
    let fallback = if lower_family.contains("mono")
        || lower_family.contains("consolas")
        || lower_family.contains("courier")
    {
        "monospace"
    } else if lower_family.contains("georgia") || lower_family.contains("times") {
        "serif"
    } else {
        "sans-serif"
    };
    s.push(("margin".to_owned(), "0".to_owned()));
    s.push((
        "font-family".to_owned(),
        format!("'{}', {fallback}", escape_css_font_family(&t.font_family)),
    ));
    s.push(("font-size".to_owned(), px(t.font_size)));
    if t.font_weight != 400 {
        s.push(("font-weight".to_owned(), t.font_weight.to_string()));
    }
    s.push(("line-height".to_owned(), format!("{:.2}", t.line_height)));
    if t.letter_spacing.abs() > 0.001 {
        s.push(("letter-spacing".to_owned(), px(t.letter_spacing)));
    }
    if t.text_align != TextAlign::Left {
        s.push((
            "text-align".to_owned(),
            match t.text_align {
                TextAlign::Left => unreachable!(),
                TextAlign::Center => "center",
                TextAlign::Right => "right",
            }
            .to_owned(),
        ));
    }
    let fill_entry = t
        .visual
        .fills
        .iter()
        .enumerate()
        .rfind(|(_, p)| paint_visible(p));
    let mut ink = Color {
        l: 0.0,
        c: 0.0,
        h: 0.0,
        a: 1.0,
    };
    if let Some((idx, fill)) = fill_entry {
        if let Paint::Solid { color, .. } = fill {
            ink = *color;
            let val = token_value(
                doc,
                st,
                n,
                &format!("fills.{idx}.color"),
                hex_with_alpha(*color),
            );
            s.push(("color".to_owned(), val));
        } else {
            let layer = paint_layer(n, fill, map_asset);
            s.push(("background-image".to_owned(), layer.image));
            s.push((
                "background-size".to_owned(),
                if layer.size == "auto" {
                    "100% 100%".to_owned()
                } else {
                    layer.size
                },
            ));
            s.push(("background-position".to_owned(), layer.position));
            s.push(("-webkit-background-clip".to_owned(), "text".to_owned()));
            s.push(("background-clip".to_owned(), "text".to_owned()));
            s.push(("color".to_owned(), "transparent".to_owned()));
        }
    }
    s.push((
        "white-space".to_owned(),
        if t.text_sizing == TextSizing::AutoWidth {
            "pre"
        } else {
            "pre-wrap"
        }
        .to_owned(),
    ));
    if t.font_style == FontStyle::Italic {
        s.push(("font-style".to_owned(), "italic".to_owned()));
    }
    let mut deco = Vec::new();
    if t.underline {
        deco.push("underline");
    }
    if t.strikethrough {
        deco.push("line-through");
    }
    if !deco.is_empty() {
        s.push(("text-decoration".to_owned(), deco.join(" ")));
    }
    if let Some(fx) = t.text_effect {
        text_effect_css(t, &fx, ink, s);
    }
}

#[allow(clippy::too_many_lines)]
fn text_effect_css(t: &TextNode, fx: &archa_models::TextEffect, ink: Color, s: &mut Vec<Decl>) {
    let fs = t.font_size;
    let rad = fx.direction.to_radians();
    let dist = (fx.offset / 100.0) * fs * 0.25;
    let dx = rad.cos() * dist;
    let dy = rad.sin() * dist;
    let opaque = (1.0 - fx.transparency / 100.0).clamp(0.0, 1.0);
    let width = ((fx.thickness / 100.0) * fs * 0.16).max(0.5);
    let with_alpha = |mut c: Color, k: f64| {
        c.a = (c.a * k).clamp(0.0, 1.0);
        hex_with_alpha(c)
    };
    let black = Color {
        l: 0.0,
        c: 0.0,
        h: 0.0,
        a: 1.0,
    };
    match fx.kind {
        TextEffectKind::Drop => {
            s.push((
                "text-shadow".to_owned(),
                format!(
                    "{} {} {} {}",
                    px(dx),
                    px(dy),
                    px((fx.blur / 100.0) * fs * 0.8),
                    with_alpha(fx.color.unwrap_or(black), opaque)
                ),
            ));
        }
        TextEffectKind::Glow => {
            let r = fs * (0.12 + (fx.spread / 100.0) * 0.6);
            let c = with_alpha(fx.color.unwrap_or(ink), opaque);
            s.push((
                "text-shadow".to_owned(),
                format!("0px 0px {} {c}, 0px 0px {} {c}", px(r), px(r / 2.0)),
            ));
        }
        TextEffectKind::Echo => {
            let base = fx.color.unwrap_or(ink);
            s.push((
                "text-shadow".to_owned(),
                format!(
                    "{} {} 0px {}, {} {} 0px {}",
                    px(dx),
                    px(dy),
                    with_alpha(base, 0.5),
                    px(dx * 2.0),
                    px(dy * 2.0),
                    with_alpha(base, 0.25)
                ),
            ));
        }
        TextEffectKind::Outline => {
            s.push((
                "-webkit-text-stroke".to_owned(),
                format!(
                    "{} {}",
                    px(width * 2.0),
                    with_alpha(fx.color.unwrap_or(black), 1.0)
                ),
            ));
            s.push(("paint-order".to_owned(), "stroke fill".to_owned()));
        }
        TextEffectKind::Background => {
            let yellow = Color {
                l: 0.905,
                c: 0.182,
                h: 98.11,
                a: 1.0,
            };
            s.push((
                "background-color".to_owned(),
                with_alpha(fx.color.unwrap_or(yellow), opaque),
            ));
            s.push((
                "padding".to_owned(),
                format!("0 {}", px((fx.spread / 100.0) * fs * 0.5)),
            ));
            s.push((
                "border-radius".to_owned(),
                px((fs * t.line_height) / 2.0 * (fx.roundness / 100.0)),
            ));
            s.push(("box-decoration-break".to_owned(), "clone".to_owned()));
        }
        TextEffectKind::Splice => {
            s.push(("color".to_owned(), "transparent".to_owned()));
            s.push((
                "-webkit-text-stroke".to_owned(),
                format!("{} {}", px(width), with_alpha(ink, 1.0)),
            ));
            s.push((
                "text-shadow".to_owned(),
                format!(
                    "{} {} 0px {}",
                    px(dx),
                    px(dy),
                    with_alpha(fx.color.unwrap_or(ink), 0.45)
                ),
            ));
        }
        TextEffectKind::Hollow => {
            s.push(("color".to_owned(), "transparent".to_owned()));
            s.push((
                "-webkit-text-stroke".to_owned(),
                format!("{} {}", px(width), with_alpha(ink, 1.0)),
            ));
        }
        TextEffectKind::Neon => {
            let base = fx.color.unwrap_or(ink);
            let p = 0.4 + (fx.intensity / 100.0) * 0.8;
            let light = Color {
                l: (base.l + (1.0 - base.l) * 0.75).min(1.0),
                c: base.c * 0.5,
                h: base.h,
                a: base.a,
            };
            s.push(("color".to_owned(), with_alpha(light, 1.0)));
            s.push((
                "text-shadow".to_owned(),
                format!(
                    "0px 0px {} {}, 0px 0px {} {}",
                    px(fs * 0.25 * p),
                    with_alpha(base, 1.0),
                    px(fs * 0.7 * p),
                    with_alpha(base, 0.9)
                ),
            ));
        }
        TextEffectKind::Glitch => {
            let c2 = fx
                .color
                .map_or_else(|| "#ff2bd6e6".to_owned(), |c| with_alpha(c, 0.9));
            s.push((
                "text-shadow".to_owned(),
                format!(
                    "{} {} 0px #00e5ffe6, {} {} 0px {c2}",
                    px(-dx),
                    px(-dy),
                    px(dx),
                    px(dy)
                ),
            ));
        }
    }
}

struct PaintLayer {
    image: String,
    position: String,
    size: String,
    repeat: String,
}

fn stops_css(stops: &[archa_models::GradientStop]) -> String {
    let mut sorted = stops.to_vec();
    sorted.sort_by(|a, b| a.position.total_cmp(&b.position));
    sorted
        .iter()
        .map(|s| format!("{} {}", hex_with_alpha(s.color), pct(s.position)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn paint_layer(
    owner: &Node,
    p: &Paint,
    map_asset: &mut impl FnMut(&str, &Node) -> String,
) -> PaintLayer {
    match p {
        Paint::Solid { color, .. } => {
            let c = hex_with_alpha(*color);
            PaintLayer {
                image: format!("linear-gradient({c}, {c})"),
                position: "0 0".to_owned(),
                size: "auto".to_owned(),
                repeat: "no-repeat".to_owned(),
            }
        }
        Paint::LinearGradient { stops, angle, .. } => PaintLayer {
            image: format!("linear-gradient({:.2}deg, {})", angle, stops_css(stops)),
            position: "0 0".to_owned(),
            size: "auto".to_owned(),
            repeat: "no-repeat".to_owned(),
        },
        Paint::RadialGradient {
            stops,
            center,
            radius,
            ..
        } => PaintLayer {
            image: format!(
                "radial-gradient(ellipse {} {} at {} {}, {})",
                pct(radius.x),
                pct(radius.y),
                pct(center.x),
                pct(center.y),
                stops_css(stops)
            ),
            position: "0 0".to_owned(),
            size: "auto".to_owned(),
            repeat: "no-repeat".to_owned(),
        },
        Paint::Image { src, fit, .. } => {
            let resolved = map_asset(src, owner);
            let image = format!("url(\"{}\")", escape_css_url(&resolved));
            if *fit == PaintFit::Tile {
                PaintLayer {
                    image,
                    position: "0 0".to_owned(),
                    size: "auto".to_owned(),
                    repeat: "repeat".to_owned(),
                }
            } else {
                PaintLayer {
                    image,
                    position: "center".to_owned(),
                    size: match fit {
                        PaintFit::Fill => "100% 100%",
                        PaintFit::Fit => "contain",
                        PaintFit::Crop | PaintFit::Tile => "cover",
                    }
                    .to_owned(),
                    repeat: "no-repeat".to_owned(),
                }
            }
        }
    }
}

fn background_css(
    doc: &Document,
    st: &mut State,
    n: &Node,
    fills: &[Paint],
    map_asset: &mut impl FnMut(&str, &Node) -> String,
    out: &mut Vec<Decl>,
) {
    let shown: Vec<(usize, &Paint)> = fills
        .iter()
        .enumerate()
        .filter(|(_, f)| paint_visible(f))
        .rev()
        .collect();
    if shown.is_empty() {
        return;
    }
    if shown.len() == 1
        && let (idx, Paint::Solid { color, .. }) = shown[0]
    {
        let val = token_value(
            doc,
            st,
            n,
            &format!("fills.{idx}.color"),
            hex_with_alpha(*color),
        );
        out.push(("background-color".to_owned(), val));
        return;
    }
    let layers: Vec<PaintLayer> = shown
        .into_iter()
        .map(|(idx, f)| match f {
            Paint::Solid { color, .. } => {
                let val = token_value(
                    doc,
                    st,
                    n,
                    &format!("fills.{idx}.color"),
                    hex_with_alpha(*color),
                );
                PaintLayer {
                    image: format!("linear-gradient({val}, {val})"),
                    position: "0 0".to_owned(),
                    size: "auto".to_owned(),
                    repeat: "no-repeat".to_owned(),
                }
            }
            other => paint_layer(n, other, map_asset),
        })
        .collect();
    out.push((
        "background-image".to_owned(),
        layers
            .iter()
            .map(|l| l.image.as_str())
            .collect::<Vec<_>>()
            .join(", "),
    ));
    if layers.iter().any(|l| l.position != "0 0") {
        out.push((
            "background-position".to_owned(),
            layers
                .iter()
                .map(|l| l.position.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        ));
    }
    if layers.iter().any(|l| l.size != "auto") {
        out.push((
            "background-size".to_owned(),
            layers
                .iter()
                .map(|l| l.size.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        ));
    }
    out.push((
        "background-repeat".to_owned(),
        layers
            .iter()
            .map(|l| l.repeat.as_str())
            .collect::<Vec<_>>()
            .join(", "),
    ));
}

fn print_el(el: &El, depth: usize) -> String {
    let pad = "  ".repeat(depth);
    let cls = if el.style.is_empty() {
        String::new()
    } else {
        format!(" class=\"{}\"", el.cls)
    };
    let open = format!("{}{cls}{}", el.tag, el.attrs);
    if let Some(raw) = &el.raw {
        return format!("{pad}<{open}{raw}");
    }
    if el.tag == "img" {
        return format!("{pad}<{open}>");
    }
    if let Some(html) = &el.html {
        return format!("{pad}<{open}>{html}</{}>", el.tag);
    }
    if let Some(text) = &el.text {
        return format!("{pad}<{open}>{}</{}>", esc(text), el.tag);
    }
    if el.children.is_empty() {
        return format!("{pad}<{open}></{}>", el.tag);
    }
    let children = el
        .children
        .iter()
        .map(|c| print_el(c, depth + 1))
        .collect::<Vec<_>>()
        .join("\n");
    format!("{pad}<{open}>\n{children}\n{pad}</{}>", el.tag)
}

#[cfg(test)]
mod tests {
    use super::*;
    use archa_models::{FrameNode, NodeBase, PolygonNode, Visual};

    fn solid(l: f64, c: f64, h: f64) -> Paint {
        Paint::Solid {
            color: Color { l, c, h, a: 1.0 },
            visible: true,
        }
    }

    fn site_doc(frames: &[(&str, f64, Option<&str>)]) -> (Document, Vec<Id>) {
        let mut doc = Document::new("Axen");
        let root_id = doc.pages[0].root_id.clone();
        let mut ids = Vec::new();
        for (name, width, href) in frames {
            let fid = Id::new();
            let mut fbase = NodeBase::new(fid.clone(), *name);
            fbase.parent_id = Some(root_id.clone());
            fbase.width = *width;
            fbase.height = 800.0;

            let tid = Id::new();
            let mut tbase = NodeBase::new(tid.clone(), "Title");
            tbase.parent_id = Some(fid.clone());
            if let Some(h) = href {
                tbase.meta.insert(
                    "href".to_owned(),
                    serde_json::Value::String((*h).to_owned()),
                );
            }
            let title = Node::Text(TextNode {
                base: tbase,
                visual: Visual {
                    fills: vec![solid(0.145, 0.0, 0.0)],
                    ..Visual::default()
                },
                text: (*name).to_owned(),
                font_family: "Geist".to_owned(),
                font_size: 24.0,
                font_weight: 600,
                line_height: 1.2,
                letter_spacing: 0.0,
                text_align: TextAlign::Left,
                text_sizing: TextSizing::AutoWidth,
                font_style: FontStyle::Normal,
                underline: false,
                strikethrough: false,
                text_case: archa_models::TextCase::None,
                list: archa_models::ListKind::None,
                text_effect: None,
                curve: 0.0,
                spans: Vec::new(),
            });

            let iid = Id::new();
            let mut ibase = NodeBase::new(iid.clone(), "Photo");
            ibase.parent_id = Some(fid.clone());
            ibase.y = 100.0;
            ibase.width = 400.0;
            ibase.height = 300.0;
            let image = Node::Image(archa_models::ImageNode {
                base: ibase,
                visual: Visual::default(),
                src: "asset:images/photo.jpg".to_owned(),
                fit: ImageFit::Crop,
                corner_radius: 0.0,
            });

            let pid = Id::new();
            let mut pbase = NodeBase::new(pid.clone(), "Star");
            pbase.parent_id = Some(fid.clone());
            pbase.x = 500.0;
            pbase.y = 100.0;
            pbase.width = 40.0;
            pbase.height = 40.0;
            let star = Node::Polygon(PolygonNode {
                base: pbase,
                visual: Visual {
                    fills: vec![solid(0.68, 0.21, 35.0)],
                    ..Visual::default()
                },
                sides: 5,
            });

            let frame = Node::Frame(FrameNode {
                base: fbase,
                visual: Visual {
                    fills: vec![solid(0.985, 0.0, 0.0)],
                    ..Visual::default()
                },
                children: vec![tid.clone(), iid.clone(), pid.clone()],
                corner_radius: 0.0,
                clip: true,
                layout: Layout::None,
                gap: 0.0,
                padding: archa_models::Padding::default(),
                align: Align::Start,
                justify: Justify::Start,
                wrap: 0,
                line_gap: None,
            });

            doc.nodes.insert(fid.clone(), frame);
            doc.nodes.insert(tid, title);
            doc.nodes.insert(iid, image);
            doc.nodes.insert(pid, star);
            if let Some(Node::Page(p)) = doc.nodes.get_mut(&root_id) {
                p.children.push(fid.clone());
            }
            ids.push(fid);
        }
        (doc, ids)
    }

    #[test]
    fn page_base_name_strips_variant_words() {
        assert_eq!(page_base_name("Home"), "home");
        assert_eq!(page_base_name("Home Mobile"), "home");
        assert_eq!(page_base_name("Home — Desktop 1440"), "home");
        assert_eq!(page_base_name("Pricing @768"), "pricing");
        assert_eq!(page_base_name("About (tablet)"), "about");
    }

    #[test]
    fn website_pages_groups_breakpoints_and_names_first_index() {
        let (doc, ids) = site_doc(&[
            ("Home", 1440.0, None),
            ("Home Mobile", 390.0, None),
            ("Pricing", 1440.0, None),
            ("Home Tablet", 768.0, None),
        ]);
        let pages = website_pages(&doc, &ids).unwrap();
        let files: Vec<&str> = pages.iter().map(|p| p.file.as_str()).collect();
        assert_eq!(files, vec!["index.html", "pricing.html"]);
        let home: Vec<(u32, u32, Option<u32>)> = pages[0]
            .variants
            .iter()
            .map(|v| (v.width, v.min_width, v.max_width))
            .collect();
        assert_eq!(
            home,
            vec![
                (1440, 1104, None),
                (768, 579, Some(1103)),
                (390, 0, Some(578))
            ]
        );
    }

    #[test]
    fn export_website_emits_media_queries_assets_fonts_svg_and_sanitized_links() {
        let (doc, ids) = site_doc(&[
            ("Home", 1440.0, None),
            ("Home Mobile", 390.0, None),
            ("Work", 1440.0, Some("https://axen.software")),
            ("BadLink", 1440.0, Some("javascript:alert(1)")),
        ]);
        let site = export_website(&doc, &ids, "Axen", |src| {
            src.strip_prefix("asset:")
                .map(|rest| format!("assets/{rest}"))
        })
        .unwrap();
        let paths: Vec<&str> = site.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            vec!["styles.css", "index.html", "work.html", "badlink.html"]
        );
        let css = String::from_utf8(site.files[0].data.clone()).unwrap();
        let index = String::from_utf8(site.files[1].data.clone()).unwrap();
        let work = String::from_utf8(site.files[2].data.clone()).unwrap();
        let bad = String::from_utf8(site.files[3].data.clone()).unwrap();

        assert!(index.contains("data-archa-width=\"1440\""));
        assert!(index.contains("data-archa-width=\"390\""));
        assert!(css.contains("@media (min-width: 915px)"));
        assert!(css.contains("@media (max-width: 914px)"));
        assert!(index.contains("<link rel=\"stylesheet\" href=\"styles.css\">"));
        assert!(index.contains("<link rel=\"stylesheet\" href=\"assets/fonts.css\">"));
        assert!(index.contains("addEventListener('resize', fit)"));
        assert!(index.contains("<svg"));
        assert!(index.contains("src=\"assets/images/photo.jpg\""));
        assert!(work.contains("<title>Work · Axen</title>"));
        assert!(work.contains("href=\"https://axen.software\""));
        assert!(!bad.contains("javascript:"));
        assert_eq!(site.fonts.len(), 1);
        assert_eq!(site.fonts[0].family, "Geist");
        assert_eq!(site.fonts[0].weights, vec![600]);
        assert!(
            site.google_css
                .as_deref()
                .unwrap()
                .contains("family=Geist:wght@600")
        );
        assert_eq!(
            site.assets,
            vec![WebsiteAsset {
                src: "asset:images/photo.jpg".to_owned(),
                path: "assets/images/photo.jpg".to_owned(),
                max_width: 400,
                max_height: 300,
            }]
        );
    }

    #[test]
    fn class_names_stay_unique_across_pages() {
        let (doc, ids) = site_doc(&[("Home", 1440.0, None), ("About", 1440.0, None)]);
        let site = export_website(&doc, &ids, "Axen", |_| None).unwrap();
        let css = String::from_utf8(site.files[0].data.clone()).unwrap();
        assert!(css.contains(".title {"));
        assert!(css.contains(".title-2 {"));
    }

    #[test]
    fn write_website_rejects_path_traversal_and_writes_zip() {
        let tmp = tempfile::tempdir().unwrap();
        let out_dir = tmp.path().join("site");
        let (doc, ids) = site_doc(&[("Home", 1440.0, None)]);
        let site = export_website(&doc, &ids, "Axen", |_| None).unwrap();
        let outcome = write_website_to_dir(
            &site,
            &out_dir,
            &WebsiteWriteOptions {
                optimize_images: false,
                zip: true,
            },
            None,
            &ExportJob::detached(),
            &mut |_| {},
        )
        .unwrap();
        assert!(Path::new(&outcome.index).exists());
        assert!(Path::new(outcome.zip.as_deref().unwrap()).exists());

        let evil = safe_join_inside(&out_dir, "../escape.html");
        assert!(evil.is_err());
    }

    #[test]
    fn css_escaping_and_scoped_renames_prevent_injection_and_text_corruption() {
        assert_eq!(
            escape_css_font_family("Evil'; }\nbody{color:red}"),
            "Evil\\'; }body{color:red}"
        );
        assert_eq!(
            escape_css_url("assets/a\"b\\c\nd.png"),
            "assets/a\\\"b\\\\cd.png"
        );
        let html = r#"<p>Literal assets/images/photo.png in text</p><img src="assets/images/photo.png"><div style="background: url(&quot;ignored&quot;); background-image: url("assets/images/photo.png")"></div>"#;
        let replaced =
            replace_asset_refs(html, "assets/images/photo.png", "assets/images/photo.jpg");
        assert!(replaced.contains("<p>Literal assets/images/photo.png in text</p>"));
        assert!(replaced.contains("src=\"assets/images/photo.jpg\""));
        assert!(replaced.contains("url(\"assets/images/photo.jpg\")"));
        assert_eq!(
            resolve_website_output_dir(Path::new("/Users/me/Desktop"), "My Site!"),
            PathBuf::from("/Users/me/Desktop/my-site")
        );
        assert!(is_filesystem_root(Path::new("/")));
        assert!(!is_filesystem_root(Path::new("/tmp/site")));
    }
}
