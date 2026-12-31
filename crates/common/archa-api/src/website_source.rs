//! Writing a website the UI already generated.
//!
//! The renderer builds the pages with the v1 exporter (`@archa/formats`, which sees the full rich-text
//! document) and hands the result here: files, the pictures to copy and the fonts to fetch. This module
//! copies and shrinks the pictures, downloads the web fonts next to the site, writes the folder and the
//! optional `.zip` beside it (what the Electron main process did).

use std::fmt::Write as _;
use std::time::Duration;

use archa_core::JobId;
use archa_export::ExportProgress;
use archa_export::html::{
    ExportFile, WebsiteAsset, WebsiteExport, WebsiteFont, WebsiteWriteOptions, WebsiteWriteOutcome,
};
use serde::Deserialize;

use crate::safe_fetch::fetch_safe_remote_bytes;
use crate::{Api, ApiError, Id, Result};

const FONT_CSS_TIMEOUT: Duration = Duration::from_secs(10);
const FONT_MAX_BYTES: u64 = 5 * 1024 * 1024;
const REMOTE_IMAGE_MAX_BYTES: u64 = 10 * 1024 * 1024;
const GOOGLE_CSS_HOST: &str = "https://fonts.googleapis.com/";
const GOOGLE_FONT_HOST: &str = "https://fonts.gstatic.com/";

/// A generated site file: relative `path`, UTF-8 `data`.
#[derive(Clone, Debug, Deserialize)]
pub struct SiteFile {
    pub path: String,
    pub data: String,
}

/// A picture to copy: where it comes from, where it goes inside the site, the size it shows at.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteAsset {
    pub from: String,
    pub path: String,
    #[serde(default)]
    pub max_width: u32,
    #[serde(default)]
    pub max_height: u32,
}

/// A web font family and the weights the site uses.
#[derive(Clone, Debug, Deserialize)]
pub struct SiteFont {
    pub family: String,
    #[serde(default)]
    pub weights: Vec<u32>,
}

/// UI-generated website to write into `dir` (the final site folder).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebsiteSourceRequest {
    /// Document the `asset:` pictures belong to.
    pub id: Id,
    pub dir: String,
    pub job_id: JobId,
    pub files: Vec<SiteFile>,
    #[serde(default)]
    pub assets: Vec<SiteAsset>,
    #[serde(default)]
    pub fonts: Vec<SiteFont>,
    #[serde(default)]
    pub google_css: Option<String>,
    #[serde(default)]
    pub optimize_images: bool,
    /// Download the web fonts into `assets/fonts` (else the page links Google Fonts).
    #[serde(default)]
    pub local_fonts: bool,
    #[serde(default)]
    pub zip: bool,
}

impl Api {
    /// Writes a UI-generated website. See the module docs.
    ///
    /// # Errors
    /// Fails when the job id is busy, the export is cancelled, or a file cannot be written.
    pub fn export_website_source(
        &self,
        request: &WebsiteSourceRequest,
        on_progress: &mut dyn FnMut(ExportProgress),
    ) -> Result<WebsiteWriteOutcome> {
        let mut files: Vec<ExportFile> = request
            .files
            .iter()
            .map(|f| ExportFile {
                path: f.path.clone(),
                data: f.data.clone().into_bytes(),
            })
            .collect();
        let mut warnings = Vec::new();
        let mut google_css = request.google_css.clone();
        if request.local_fonts
            && let Some(url) = google_css.clone()
        {
            match localize_google_fonts(&url, &|u, max| {
                fetch_safe_remote_bytes(u, max, FONT_CSS_TIMEOUT, 3)
            }) {
                Ok(local) => {
                    files.push(ExportFile {
                        path: "assets/fonts.css".to_owned(),
                        data: local.css.into_bytes(),
                    });
                    files.extend(local.files);
                    google_css = None;
                }
                Err(e) => warnings.push(format!("fonts stay online: {e}")),
            }
        }
        let site = WebsiteExport {
            files,
            pages: Vec::new(),
            assets: request
                .assets
                .iter()
                .map(|a| WebsiteAsset {
                    src: a.from.clone(),
                    path: a.path.clone(),
                    max_width: a.max_width,
                    max_height: a.max_height,
                })
                .collect(),
            fonts: request
                .fonts
                .iter()
                .map(|f| WebsiteFont {
                    family: f.family.clone(),
                    weights: f.weights.clone(),
                })
                .collect(),
            google_css,
        };
        let resolver = |src: &str| -> std::result::Result<Vec<u8>, String> {
            if src.starts_with("http://") || src.starts_with("https://") {
                return fetch_safe_remote_bytes(src, REMOTE_IMAGE_MAX_BYTES, FONT_CSS_TIMEOUT, 3);
            }
            self.read_asset(&request.id, src).map_err(|e| e.to_string())
        };
        let job = self.start_job(&request.job_id)?;
        let result = archa_export::html::write_website_to_dir(
            &site,
            std::path::Path::new(&request.dir),
            &WebsiteWriteOptions {
                optimize_images: request.optimize_images,
                zip: request.zip,
            },
            Some(&resolver),
            &job,
            on_progress,
        );
        self.end_job(&request.job_id);
        let mut outcome = result.map_err(ApiError::from)?;
        warnings.extend(outcome.warnings);
        outcome.warnings = warnings;
        Ok(outcome)
    }
}

/// A site's fonts after download: the stylesheet to write as `assets/fonts.css` and the font files.
#[derive(Debug)]
pub(crate) struct LocalFonts {
    pub css: String,
    pub files: Vec<ExportFile>,
}

/// Downloads a URL (at most the given number of bytes).
pub(crate) type Fetch = dyn Fn(&str, u64) -> std::result::Result<Vec<u8>, String>;

/// Fetches the Google Fonts stylesheet at `css_url` and every font file it names (only
/// `fonts.gstatic.com`), returning a stylesheet that points at `fonts/<file>` beside it.
pub(crate) fn localize_google_fonts(
    css_url: &str,
    fetch: &Fetch,
) -> std::result::Result<LocalFonts, String> {
    if !css_url.starts_with(GOOGLE_CSS_HOST) {
        return Err("not a Google Fonts stylesheet".to_owned());
    }
    let css = String::from_utf8(fetch(css_url, FONT_MAX_BYTES)?)
        .map_err(|_| "font stylesheet is not UTF-8".to_owned())?;
    let mut out = String::with_capacity(css.len());
    let mut files: Vec<ExportFile> = Vec::new();
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut rest = css.as_str();
    while let Some(start) = rest.find("url(") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        let Some(end) = after.find(')') else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let url = after[..end].trim().trim_matches(['"', '\'']);
        if url.starts_with(GOOGLE_FONT_HOST) {
            let local = if let Some((_, l)) = seen.iter().find(|(u, _)| u == url) {
                l.clone()
            } else {
                let data = fetch(url, FONT_MAX_BYTES)?;
                let name = font_file_name(url, seen.len());
                files.push(ExportFile {
                    path: format!("assets/fonts/{name}"),
                    data,
                });
                seen.push((url.to_owned(), name.clone()));
                name
            };
            let _ = write!(out, "url(fonts/{local})");
        } else {
            out.push_str(&rest[start..=start + 4 + end]);
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(LocalFonts { css: out, files })
}

fn font_file_name(url: &str, index: usize) -> String {
    let last = url
        .split(['?', '#'])
        .next()
        .and_then(|p| p.rsplit('/').next())
        .unwrap_or("font");
    let ext = last.rsplit_once('.').map_or("woff2", |(_, e)| e);
    let stem: String = last
        .rsplit_once('.')
        .map_or(last, |(s, _)| s)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(24)
        .collect();
    format!("font-{index}-{stem}.{ext}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSS: &str = "/* latin */\n@font-face {\n  font-family: 'Inter';\n  font-weight: 600;\n  src: url(https://fonts.gstatic.com/s/inter/v13/UcC73FwrK3iLTeHuS_fvQtMwCp50KnMa1ZL7.woff2) format('woff2');\n}\n@font-face {\n  font-family: 'Inter';\n  font-weight: 700;\n  src: url(https://fonts.gstatic.com/s/inter/v13/UcC73FwrK3iLTeHuS_fvQtMwCp50KnMa1ZL7.woff2) format('woff2');\n}\n.x { background: url(https://example.com/a.png); }\n";

    fn fake(url: &str, _max: u64) -> std::result::Result<Vec<u8>, String> {
        if url.starts_with(GOOGLE_CSS_HOST) {
            Ok(CSS.as_bytes().to_vec())
        } else if url.starts_with(GOOGLE_FONT_HOST) {
            Ok(b"wOF2fake".to_vec())
        } else {
            Err(format!("unexpected fetch {url}"))
        }
    }

    #[test]
    fn fonts_are_copied_next_to_the_site_and_the_css_points_at_them() {
        let local = localize_google_fonts(
            "https://fonts.googleapis.com/css2?family=Inter:wght@600;700&display=swap",
            &fake,
        )
        .unwrap();
        assert_eq!(local.files.len(), 1, "one file, shared by both weights");
        assert!(local.files[0].path.starts_with("assets/fonts/font-0-"));
        assert!(local.css.contains("url(fonts/font-0-"));
        assert!(!local.css.contains("fonts.gstatic.com"));
        assert!(
            local.css.contains("url(https://example.com/a.png)"),
            "foreign urls are left alone"
        );
    }

    #[test]
    fn only_google_fonts_urls_are_accepted() {
        let err = localize_google_fonts("https://evil.example/css", &fake).unwrap_err();
        assert!(err.contains("Google Fonts"));
    }

    #[test]
    fn a_failed_font_download_fails_the_whole_localisation() {
        let failing = |u: &str, _m: u64| -> std::result::Result<Vec<u8>, String> {
            if u.starts_with(GOOGLE_FONT_HOST) {
                Err("offline".to_owned())
            } else {
                Ok(CSS.as_bytes().to_vec())
            }
        };
        assert!(
            localize_google_fonts("https://fonts.googleapis.com/css2?family=Inter", &failing)
                .is_err()
        );
    }
}
