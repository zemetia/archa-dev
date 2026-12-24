//! Safe download helpers ported from Electron v1.20.0 `apps/desktop/src/main/browser-image.ts`.
//! Enforces strict URL validation (SSRF / scheme guards), MIME sniffing from magic bytes,
//! safe destination path resolution (no traversal, no silent overwrite), and size caps.

use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use ureq::ResponseExt;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

use archa_tools::url::{is_forbidden_ip, validate_public_url};

/// Maximum downloaded asset size (30 MiB), matching Electron v1.20.0 `MAX_DOWNLOAD_BYTES`.
pub const MAX_DOWNLOAD_BYTES: usize = 30 * 1024 * 1024;
/// Maximum raw HTML source fetched from the server (5 MiB).
pub const MAX_RAW_SOURCE_BYTES: usize = 5 * 1024 * 1024;
/// HTTP request timeout matching Electron v1.20.0 (30 s).
const FETCH_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum manual HTTP redirect hops (every hop is validated with `validate_public_url`).
const MAX_REDIRECTS: usize = 5;

/// `ureq` resolver that resolves once, rejects if **any** returned IP is forbidden (loopback,
/// RFC1918, CGNAT `100.64.0.0/10`, `192.0.0.0/24`, link-local, ULA, unspecified, broadcast,
/// multicast, or IPv6-embedded private IPv4), and pins the validated socket addresses so `ureq`
/// connects directly without a second DNS lookup (no DNS rebinding window).
#[derive(Debug, Default)]
struct PublicOnlyResolver<R = DefaultResolver>(R);

impl<R: Resolver> Resolver for PublicOnlyResolver<R> {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let host = uri
            .host()
            .unwrap_or_default()
            .trim_end_matches('.')
            .to_ascii_lowercase();
        if host == "localhost" || host.ends_with(".localhost") || host == "tauri.localhost" {
            return Err(ureq::Error::HostNotFound);
        }
        let addrs = self.0.resolve(uri, config, timeout)?;
        if addrs.iter().any(|addr| is_forbidden_ip(addr.ip())) {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(addrs)
    }
}

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn sanitize_filename(raw: &str) -> String {
    // Strip Windows Alternate Data Stream suffix (`file.png:stream`).
    let no_ads = raw.split(':').next().unwrap_or(raw);
    let trimmed = no_ads.trim_end_matches(['.', ' ']);
    let replaced: String = trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let cleaned = replaced.trim_matches(['-', ' ']).trim_end_matches('.');
    if cleaned.is_empty() {
        return "image".to_owned();
    }
    let stem = cleaned.split('.').next().unwrap_or(cleaned);
    if WINDOWS_RESERVED_NAMES.contains(&stem.to_ascii_uppercase().as_str()) {
        format!("_{cleaned}")
    } else {
        cleaned.to_owned()
    }
}

/// Sniffs real image MIME type from the first magic bytes (servers often send the wrong Content-Type).
#[must_use]
pub fn sniff_mime(buf: &[u8]) -> Option<&'static str> {
    if buf.len() >= 4 && buf[0] == 0x89 && &buf[1..4] == b"PNG" {
        return Some("image/png");
    }
    if buf.len() >= 3 && buf[0] == 0xff && buf[1] == 0xd8 && buf[2] == 0xff {
        return Some("image/jpeg");
    }
    if buf.len() >= 4 && &buf[0..4] == b"GIF8" {
        return Some("image/gif");
    }
    if buf.len() >= 12 && &buf[0..4] == b"RIFF" && &buf[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if buf.len() >= 12 && (&buf[4..12] == b"ftypavif" || &buf[4..12] == b"ftypavis") {
        return Some("image/avif");
    }
    if buf.len() >= 2 && &buf[0..2] == b"BM" {
        return Some("image/bmp");
    }
    let head_len = buf.len().min(512);
    let head = String::from_utf8_lossy(&buf[..head_len])
        .trim_start()
        .to_ascii_lowercase();
    if head.starts_with("<svg") || (head.starts_with("<?xml") && head.contains("<svg")) {
        return Some("image/svg+xml");
    }
    None
}

/// File extension matching a MIME type.
#[must_use]
pub fn extension_for_mime(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/svg+xml" => "svg",
        "image/avif" => "avif",
        "image/bmp" => "bmp",
        "image/x-icon" | "image/vnd.microsoft.icon" => "ico",
        _ => "img",
    }
}

/// Derives a sanitized filename from a URL/source string and MIME type.
#[must_use]
pub fn file_name_for(source: &str, mime: &str) -> String {
    let raw_base = if source.starts_with("data:") {
        "image"
    } else {
        source
            .split(['?', '#'])
            .next()
            .and_then(|s| s.rsplit('/').next())
            .filter(|s| !s.is_empty())
            .unwrap_or("image")
    };
    let stem = raw_base
        .rsplit_once('.')
        .filter(|(_, ext)| {
            (2..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric())
        })
        .map_or(raw_base, |(s, _)| s);
    let cleaned = sanitize_filename(stem);
    let trimmed = cleaned.trim_matches('-');
    let final_stem = if trimmed.is_empty() {
        "image"
    } else {
        &trimmed[..trimmed.len().min(60)]
    };
    format!("{final_stem}.{}", extension_for_mime(mime))
}

fn has_parent_dir(path: &Path) -> bool {
    path.components().any(|c| matches!(c, Component::ParentDir))
}

/// Checks that no existing component in `target` (relative to `base`) is a symlink/junction.
fn ensure_no_symlink(base: &Path, target: &Path) -> Result<(), String> {
    if let Ok(meta) = std::fs::symlink_metadata(target)
        && meta.file_type().is_symlink()
    {
        return Err(format!(
            "refusing to write through symlink: {}",
            target.display()
        ));
    }
    if let Ok(canon_base) = std::fs::canonicalize(base)
        && target.exists()
        && let Ok(canon_target) = std::fs::canonicalize(target)
        && !canon_target.starts_with(&canon_base)
    {
        return Err(format!(
            "resolved path escapes destination directory: {}",
            target.display()
        ));
    }
    Ok(())
}

/// Resolves a safe destination path inside `default_dir` or an explicit absolute `dest`.
/// Rejects relative paths, `..` traversal components, and symlinks/junctions escaping the folder.
/// Never overwrites existing files (appends `-2`, `-3`, ... matching Electron `saveImage`).
pub fn safe_save_path(
    default_dir: &Path,
    dest: Option<&str>,
    fallback_name: &str,
) -> Result<PathBuf, String> {
    let (dir, raw_wanted) = if let Some(d) = dest.map(str::trim).filter(|s| !s.is_empty()) {
        let p = Path::new(d);
        if !p.is_absolute() {
            return Err("download path must be absolute".to_owned());
        }
        if has_parent_dir(p) {
            return Err("download path must not contain `..`".to_owned());
        }
        let as_file = p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            let clean_ext = e
                .split(':')
                .next()
                .unwrap_or(e)
                .trim_end_matches(['.', ' ']);
            (2..=5).contains(&clean_ext.len())
                && clean_ext.chars().all(|c| c.is_ascii_alphanumeric())
        });
        if as_file {
            let parent = p
                .parent()
                .ok_or_else(|| "download file path has no parent directory".to_owned())?;
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(fallback_name);
            (parent.to_path_buf(), name.to_owned())
        } else {
            (p.to_path_buf(), fallback_name.to_owned())
        }
    } else {
        (default_dir.to_path_buf(), fallback_name.to_owned())
    };

    std::fs::create_dir_all(&dir).map_err(|e| format!("failed to create download dir: {e}"))?;
    if let Ok(meta) = std::fs::symlink_metadata(&dir)
        && meta.file_type().is_symlink()
    {
        return Err(format!(
            "refusing to save into symlink directory: {}",
            dir.display()
        ));
    }

    let wanted = sanitize_filename(&raw_wanted);
    let wanted_path = Path::new(&wanted);
    let stem = wanted_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image");
    let ext = wanted_path
        .extension()
        .and_then(|e| e.to_str())
        .map_or_else(String::new, |e| format!(".{e}"));
    let mut candidate = dir.join(format!("{stem}{ext}"));
    let mut i = 2_u32;
    while candidate.exists() {
        ensure_no_symlink(&dir, &candidate)?;
        candidate = dir.join(format!("{stem}-{i}{ext}"));
        i += 1;
    }
    ensure_no_symlink(&dir, &candidate)?;
    Ok(candidate)
}

/// Decodes a `data:` URL (base64 or percent-encoded) enforcing `max_bytes`.
pub fn decode_data_url(src: &str, max_bytes: usize) -> Result<(Vec<u8>, String), String> {
    let rest = src
        .strip_prefix("data:")
        .ok_or_else(|| "malformed data: URL".to_owned())?;
    let (meta, payload) = rest
        .split_once(',')
        .ok_or_else(|| "malformed data: URL (missing comma)".to_owned())?;
    let (declared, is_base64) = if let Some(prefix) = meta.strip_suffix(";base64") {
        (prefix.trim().to_ascii_lowercase(), true)
    } else {
        (meta.trim().to_ascii_lowercase(), false)
    };
    let bytes = if is_base64 {
        if payload.len() > (max_bytes / 3 + 4) * 4 {
            return Err(format!(
                "data: URL exceeds {} MB limit",
                max_bytes / 1024 / 1024
            ));
        }
        STANDARD
            .decode(payload.trim())
            .map_err(|e| format!("invalid base64 in data: URL: {e}"))?
    } else {
        percent_decode(payload)?
    };
    if bytes.len() > max_bytes {
        return Err(format!(
            "downloaded data exceeds {} MB limit",
            max_bytes / 1024 / 1024
        ));
    }
    Ok((bytes, declared))
}

fn percent_decode(input: &str) -> Result<Vec<u8>, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3])
                .map_err(|_| "invalid percent-encoding".to_owned())?;
            let val = u8::from_str_radix(hex, 16)
                .map_err(|_| "invalid percent-encoding hex".to_owned())?;
            out.push(val);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Ok(out)
}

fn resolve_redirect_url_raw(current: &str, location: &str) -> Result<String, String> {
    let loc = location.trim();
    if loc.is_empty() {
        return Err("redirect missing Location header".to_owned());
    }
    if loc.contains("://")
        || loc.starts_with("javascript:")
        || loc.starts_with("file:")
        || loc.starts_with("data:")
    {
        return Ok(loc.to_owned());
    }
    let Some((scheme, rest)) = current.split_once("://") else {
        return Err("invalid base URL for redirect".to_owned());
    };
    let origin_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let origin = format!("{scheme}://{}", &rest[..origin_end]);
    let resolved = if let Some(rel) = loc.strip_prefix("//") {
        format!("{scheme}://{rel}")
    } else if loc.starts_with('/') {
        format!("{origin}{loc}")
    } else {
        let path_part = &rest[origin_end..];
        let dir = path_part.rfind('/').map_or("/", |idx| &path_part[..=idx]);
        format!("{origin}{dir}{loc}")
    };
    Ok(resolved)
}

/// Fetches bytes from a public `http(s)` URL with DNS pinning and SSRF validation on the initial
/// URL, EVERY redirect hop, and final URL, plus timeout and hard size cap.
pub fn fetch_url_bytes(
    raw_url: &str,
    max_bytes: usize,
    accept: &str,
    referer: Option<&str>,
) -> Result<(Vec<u8>, String, String), String> {
    let config = Config::builder()
        .timeout_global(Some(FETCH_TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build();
    let agent = ureq::Agent::with_parts(
        config,
        DefaultConnector::default(),
        PublicOnlyResolver::<DefaultResolver>::default(),
    );
    fetch_url_bytes_with_agent(
        raw_url,
        max_bytes,
        accept,
        referer,
        &agent,
        &validate_public_url,
    )
}

fn fetch_url_bytes_with_agent(
    raw_url: &str,
    max_bytes: usize,
    accept: &str,
    referer: Option<&str>,
    agent: &ureq::Agent,
    validate: &dyn Fn(&str) -> Result<String, String>,
) -> Result<(Vec<u8>, String, String), String> {
    let mut url = validate(raw_url)?;

    for hop in 0..=MAX_REDIRECTS {
        let mut req = agent.get(&url).header("Accept", accept);
        if let Some(r) = referer.filter(|r| r.starts_with("http://") || r.starts_with("https://")) {
            req = req.header("Referer", r);
        }
        let resp = req.call().map_err(|e| format!("request failed: {e}"))?;
        let status = resp.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if hop >= MAX_REDIRECTS {
                return Err(format!("too many redirects (limit {MAX_REDIRECTS})"));
            }
            let loc = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| format!("redirect HTTP {status} missing Location header"))?;
            let next_raw = resolve_redirect_url_raw(&url, loc)?;
            url = validate(&next_raw)?;
            continue;
        }
        let final_url = resp.get_uri().to_string();
        let _ = validate(&final_url)?;

        if status >= 400 {
            return Err(format!("server answered HTTP {status} for {final_url}"));
        }
        if let Some(len) = resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<usize>().ok())
            && len > max_bytes
        {
            return Err(format!(
                "file is {} KB; the limit is {} MB",
                len / 1024,
                max_bytes / (1024 * 1024)
            ));
        }

        let content_type = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();

        let mut body = Vec::new();
        resp.into_body()
            .into_reader()
            .take(u64::try_from(max_bytes + 1).unwrap_or(u64::MAX))
            .read_to_end(&mut body)
            .map_err(|e| format!("failed reading response body: {e}"))?;

        if body.len() > max_bytes {
            return Err(format!(
                "downloaded file exceeds {} MB limit",
                max_bytes / (1024 * 1024)
            ));
        }

        return Ok((body, content_type, final_url));
    }

    Err(format!("too many redirects (limit {MAX_REDIRECTS})"))
}

/// Validates that `buf` is an image (via magic bytes or declared `image/*`), picks a safe path, and writes it.
pub fn save_image_bytes(
    buf: &[u8],
    declared_mime: &str,
    source: &str,
    default_dir: &Path,
    dest: Option<&str>,
) -> Result<(PathBuf, String), String> {
    if buf.len() > MAX_DOWNLOAD_BYTES {
        return Err(format!(
            "file exceeds {} MB limit",
            MAX_DOWNLOAD_BYTES / (1024 * 1024)
        ));
    }
    let mime = sniff_mime(buf)
        .or_else(|| declared_mime.starts_with("image/").then_some(declared_mime))
        .ok_or_else(|| {
            let what = if declared_mime.contains("html") {
                "a web page"
            } else if declared_mime.is_empty() {
                "not a picture"
            } else {
                declared_mime
            };
            format!("{source} is {what}, not an image")
        })?
        .to_owned();
    let fallback = file_name_for(source, &mime);
    let path = safe_save_path(default_dir, dest, &fallback)?;
    std::fs::write(&path, buf).map_err(|e| format!("failed to write {}: {e}", path.display()))?;
    Ok((path, mime))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffs_real_image_magic_bytes() {
        assert_eq!(sniff_mime(b"\x89PNG\r\n\x1a\nxxxx"), Some("image/png"));
        assert_eq!(sniff_mime(b"\xff\xd8\xff\xe0rest"), Some("image/jpeg"));
        assert_eq!(sniff_mime(b"GIF89a......"), Some("image/gif"));
        assert_eq!(sniff_mime(b"RIFF\x00\x00\x00\x00WEBP"), Some("image/webp"));
        assert_eq!(sniff_mime(b"\x00\x00\x00\x1cftypavif"), Some("image/avif"));
        assert_eq!(sniff_mime(b"BMxxxxxx"), Some("image/bmp"));
        assert_eq!(
            sniff_mime(b"  <svg xmlns='http://www.w3.org/2000/svg'></svg>"),
            Some("image/svg+xml")
        );
        assert_eq!(sniff_mime(b"<!doctype html><html>"), None);
    }

    #[test]
    fn file_name_sanitizes_and_sets_extension() {
        assert_eq!(
            file_name_for(
                "https://example.com/assets/hero banner.php?v=1",
                "image/png"
            ),
            "hero-banner.png"
        );
        assert_eq!(
            file_name_for("data:image/jpeg;base64,abc", "image/jpeg"),
            "image.jpg"
        );
    }

    #[test]
    fn safe_save_path_rejects_relative_and_traversal_and_avoids_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        assert!(safe_save_path(dir.path(), Some("relative/file.png"), "a.png").is_err());
        let traversal = dir.path().join("..").join("escape.png");
        assert!(safe_save_path(dir.path(), traversal.to_str(), "a.png").is_err());

        let first = safe_save_path(dir.path(), None, "hero.png").unwrap();
        assert_eq!(first.file_name().unwrap(), "hero.png");
        std::fs::write(&first, b"1").unwrap();

        let second = safe_save_path(dir.path(), None, "hero.png").unwrap();
        assert_eq!(second.file_name().unwrap(), "hero-2.png");

        // Explicit file path also MUST NOT overwrite existing file.
        let explicit = safe_save_path(dir.path(), first.to_str(), "hero.png").unwrap();
        assert_eq!(explicit.file_name().unwrap(), "hero-2.png");

        // Windows reserved names, ADS colons, and trailing dots/spaces are sanitized.
        assert_eq!(sanitize_filename("CON.png"), "_CON.png");
        assert_eq!(sanitize_filename("nul"), "_nul");
        assert_eq!(sanitize_filename("file.png:stream"), "file.png");
        assert_eq!(sanitize_filename("hero.png. "), "hero.png");
    }

    #[test]
    fn fetch_blocks_redirect_to_metadata_and_file_and_loops() {
        use std::io::Write;
        use std::net::TcpListener;

        fn spawn_redirect(location: &'static str) -> String {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten().take(8) {
                    let mut s = stream;
                    let mut buf = [0u8; 1024];
                    let _ = s.read(&mut buf);
                    let resp = format!(
                        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = s.write_all(resp.as_bytes());
                }
            });
            format!("http://{addr}/start")
        }

        let agent = ureq::Agent::with_parts(
            Config::builder()
                .timeout_global(Some(Duration::from_secs(5)))
                .max_redirects(0)
                .http_status_as_error(false)
                .build(),
            DefaultConnector::default(),
            DefaultResolver::default(),
        );
        let allow_start_only = |u: &str| {
            if u.starts_with("http://127.0.0.1:") {
                Ok(u.to_owned())
            } else {
                Err("forbidden target".to_owned())
            }
        };

        let ssrf = spawn_redirect("http://169.254.169.254/latest/meta-data/");
        assert!(
            fetch_url_bytes_with_agent(&ssrf, 1024, "*/*", None, &agent, &allow_start_only)
                .is_err()
        );

        let file_redir = spawn_redirect("file:///etc/passwd");
        assert!(
            fetch_url_bytes_with_agent(&file_redir, 1024, "*/*", None, &agent, &allow_start_only)
                .is_err()
        );

        let nat64 = spawn_redirect("http://[64:ff9b::a9fe:a9fe]/");
        assert!(
            fetch_url_bytes_with_agent(&nat64, 1024, "*/*", None, &agent, &allow_start_only)
                .is_err()
        );

        let loop_url = spawn_redirect("/start");
        let err =
            fetch_url_bytes_with_agent(&loop_url, 1024, "*/*", None, &agent, &allow_start_only)
                .unwrap_err();
        assert!(err.contains("too many redirects"), "got: {err}");
    }

    #[test]
    fn decodes_data_urls_and_enforces_size_limit() {
        let (bytes, mime) = decode_data_url("data:image/png;base64,aGk=", 1024).unwrap();
        assert_eq!(mime, "image/png");
        assert_eq!(bytes, b"hi");

        let (plain, mime2) = decode_data_url("data:image/svg+xml,%3Csvg%3E", 1024).unwrap();
        assert_eq!(mime2, "image/svg+xml");
        assert_eq!(plain, b"<svg>");

        assert!(decode_data_url("data:image/png;base64,aGk=", 1).is_err());
    }

    #[test]
    fn public_only_resolver_blocks_dns_rebinding_to_private_ips() {
        use std::net::SocketAddr;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        #[derive(Debug)]
        struct MockResolver {
            addr: SocketAddr,
            calls: Arc<AtomicUsize>,
        }

        impl Resolver for MockResolver {
            fn resolve(
                &self,
                _uri: &Uri,
                _config: &Config,
                _timeout: NextTimeout,
            ) -> Result<ResolvedSocketAddrs, ureq::Error> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                let mut out = self.empty();
                out.push(self.addr);
                Ok(out)
            }
        }

        for forbidden in [
            "127.0.0.1:8080",
            "10.0.0.5:80",
            "172.16.0.1:80",
            "192.168.1.10:80",
            "100.64.0.1:80",
            "192.0.0.1:80",
            "169.254.169.254:80",
            "[::1]:8080",
            "[::ffff:127.0.0.1]:80",
            "[fc00::1]:80",
            "[fe80::1]:80",
        ] {
            let calls = Arc::new(AtomicUsize::new(0));
            let resolver = PublicOnlyResolver(MockResolver {
                addr: forbidden.parse().unwrap(),
                calls: Arc::clone(&calls),
            });
            let uri: Uri = "http://public.example/image.png".parse().unwrap();
            assert!(
                resolver
                    .resolve(&uri, &Config::default(), NextTimeout::default())
                    .is_err(),
                "mock DNS resolving to {forbidden} must be rejected"
            );
            assert_eq!(calls.load(Ordering::SeqCst), 1, "must resolve exactly once");
        }

        // Public IP passes and resolves exactly once (pinned address returned).
        let calls = Arc::new(AtomicUsize::new(0));
        let resolver = PublicOnlyResolver(MockResolver {
            addr: "93.184.216.34:80".parse().unwrap(),
            calls: Arc::clone(&calls),
        });
        let uri: Uri = "http://public.example/image.png".parse().unwrap();
        let addrs = resolver
            .resolve(&uri, &Config::default(), NextTimeout::default())
            .expect("public IP should be allowed");
        assert_eq!(addrs.len(), 1);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn fetch_rejects_blocked_urls_before_network() {
        for bad in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "http://tauri.localhost/",
            "http://localhost/secret",
            "http://sub.localhost/secret",
            "http://127.0.0.1/secret",
            "http://10.0.0.1/secret",
            "http://172.16.0.1/secret",
            "http://192.168.1.1/secret",
            "http://100.64.0.1/secret",
            "http://192.0.0.1/secret",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::1]/secret",
            "http://[::ffff:127.0.0.1]/secret",
            "http://[64:ff9b::a9fe:a9fe]/",
            "http://[::a9fe:a9fe]/",
            "http://[fc00::1]/secret",
            "http://[fe80::1]/secret",
        ] {
            assert!(
                fetch_url_bytes(bad, 1024, "*/*", None).is_err(),
                "should reject: {bad}"
            );
        }
    }

    #[test]
    fn fetch_url_bytes_rejects_hostname_resolving_to_local_listener() {
        use std::io::Write;
        use std::net::TcpListener;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        #[derive(Debug)]
        struct RebindResolver(std::net::SocketAddr);
        impl Resolver for RebindResolver {
            fn resolve(
                &self,
                _uri: &Uri,
                _config: &Config,
                _timeout: NextTimeout,
            ) -> Result<ResolvedSocketAddrs, ureq::Error> {
                let mut out = self.empty();
                out.push(self.0);
                Ok(out)
            }
        }

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_bg = Arc::clone(&hits);
        listener.set_nonblocking(true).unwrap();

        let agent = ureq::Agent::with_parts(
            Config::builder()
                .timeout_global(Some(Duration::from_secs(5)))
                .max_redirects(0)
                .http_status_as_error(false)
                .build(),
            DefaultConnector::default(),
            PublicOnlyResolver(RebindResolver(addr)),
        );
        let res = fetch_url_bytes_with_agent(
            "http://evil-rebind.example/secret.png",
            1024,
            "*/*",
            None,
            &agent,
            &validate_public_url,
        );
        assert!(res.is_err(), "DNS rebinding to loopback must fail");
        if let Ok((mut s, _)) = listener.accept() {
            hits_bg.fetch_add(1, Ordering::SeqCst);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
        }
        assert_eq!(
            hits.load(Ordering::SeqCst),
            0,
            "local listener must NEVER be contacted"
        );
    }
}
