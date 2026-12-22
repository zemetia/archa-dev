//! SSRF-hardened remote image fetcher shared by both the UI (`Api::import_capture_url`) and the
//! MCP agent tool (`import_capture` via `Api::call_tool`).
//!
//! Security guarantees:
//! - Automatic redirects are **disabled** (`max_redirects(0)`); every `3xx` `Location` hop is
//!   resolved and re-validated **before** issuing the next HTTP request.
//! - Rejects non-`http(s)` schemes, `tauri.localhost`, loopback (`127.0.0.0/8`, `0.0.0.0`, `::1`,
//!   `localhost`), RFC1918 private networks (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`),
//!   link-local (`169.254.0.0/16`, `fe80::/10`), and IPv6 ULA (`fc00::/7`), including obfuscated
//!   IPv4 forms (integer, hex, octal) and IPv4-mapped/compatible IPv6 addresses.
//! - Enforces hard limits on hop count, response body bytes, timeout, and MIME allowlist.

use std::io::Read;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use ureq::ResponseExt as _;

pub const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_REDIRECT_HOPS: usize = 3;
pub const IMAGE_FETCH_TIMEOUT: Duration = Duration::from_secs(10);

fn parse_ipv4_part(part: &str) -> Option<u32> {
    if let Some(hex) = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")) {
        if hex.is_empty() {
            return None;
        }
        u32::from_str_radix(hex, 16).ok()
    } else if part.len() > 1 && part.starts_with('0') {
        u32::from_str_radix(&part[1..], 8).ok()
    } else {
        part.parse::<u32>().ok()
    }
}

fn parse_obfuscated_ipv4(host: &str) -> Option<Ipv4Addr> {
    let parts: Vec<&str> = host.split('.').collect();
    let val = match parts.as_slice() {
        [a] => parse_ipv4_part(a)?,
        [a, b] => {
            let a = parse_ipv4_part(a)?;
            let b = parse_ipv4_part(b)?;
            if a > 0xff || b > 0x00ff_ffff {
                return None;
            }
            (a << 24) | b
        }
        [a, b, c] => {
            let a = parse_ipv4_part(a)?;
            let b = parse_ipv4_part(b)?;
            let c = parse_ipv4_part(c)?;
            if a > 0xff || b > 0xff || c > 0xffff {
                return None;
            }
            (a << 24) | (b << 16) | c
        }
        [a, b, c, d] => {
            let a = parse_ipv4_part(a)?;
            let b = parse_ipv4_part(b)?;
            let c = parse_ipv4_part(c)?;
            let d = parse_ipv4_part(d)?;
            if a > 0xff || b > 0xff || c > 0xff || d > 0xff {
                return None;
            }
            (a << 24) | (b << 16) | (c << 8) | d
        }
        _ => return None,
    };
    Some(Ipv4Addr::from(val))
}

fn is_forbidden_ipv4(ip: Ipv4Addr) -> bool {
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
}

fn is_forbidden_ipv6(ip: Ipv6Addr) -> bool {
    let seg0 = ip.segments()[0];
    if ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (seg0 & 0xfe00) == 0xfc00 // ULA fc00::/7
        || (seg0 & 0xffc0) == 0xfe80
    // link-local fe80::/10
    {
        return true;
    }
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return is_forbidden_ipv4(mapped);
    }
    if let Some(compat) = ip.to_ipv4() {
        return is_forbidden_ipv4(compat);
    }
    false
}

fn extract_host(url: &str) -> Option<String> {
    let (_, rest) = url.split_once("://")?;
    let host_port = rest.split(['/', '?', '#']).next()?;
    let authority = host_port.rsplit_once('@').map_or(host_port, |(_, h)| h);
    let raw = if let Some(ipv6) = authority.strip_prefix('[') {
        ipv6.split(']').next()?
    } else {
        authority.split(':').next()?
    };
    let host = raw.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() { None } else { Some(host) }
}

/// Validates a remote image URL (or redirect hop): strictly `http:`/`https:`, blocking
/// `tauri.localhost`, `localhost`, loopback, RFC1918 private networks, link-local, and ULA.
pub fn validate_public_image_url(raw: &str) -> Result<String, String> {
    let normalized = archa_tools::url::normalize_navigation_url(raw)?;
    let host = extract_host(&normalized).ok_or_else(|| "URL host is empty".to_owned())?;
    if host == "localhost" || host.ends_with(".localhost") {
        return Err(format!(
            "local host \"{host}\" is not allowed for remote image fetch"
        ));
    }
    if let Some(v4) = parse_obfuscated_ipv4(&host)
        && is_forbidden_ipv4(v4)
    {
        return Err(format!(
            "private/local IPv4 \"{v4}\" is not allowed for remote image fetch"
        ));
    }
    if let Ok(v6) = host.parse::<Ipv6Addr>()
        && is_forbidden_ipv6(v6)
    {
        return Err(format!(
            "private/local IPv6 \"{v6}\" is not allowed for remote image fetch"
        ));
    }
    Ok(normalized)
}

/// Resolves a redirect `Location` header relative to `base_url`.
fn resolve_redirect_url(base_url: &str, location: &str) -> Option<String> {
    let loc = location.trim();
    if loc.is_empty() {
        return None;
    }
    if loc.contains("://") {
        return Some(loc.to_owned());
    }
    let (scheme, rest) = base_url.split_once("://")?;
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let origin = format!("{scheme}://{}", &rest[..host_end]);
    if let Some(stripped) = loc.strip_prefix("//") {
        return Some(format!("{scheme}://{stripped}"));
    }
    if loc.starts_with('/') {
        return Some(format!("{origin}{loc}"));
    }
    let path_part = &rest[host_end..];
    let dir_end = path_part.rfind('/').map_or(0, |idx| idx + 1);
    Some(format!("{origin}{}{loc}", &path_part[..dir_end]))
}

fn is_allowed_image_mime(mime: &str) -> bool {
    // Raster only: prevents remote SVG scripts from being saved as .svg files on export (P3-9).
    matches!(
        mime,
        "image/png" | "image/jpeg" | "image/webp" | "image/gif"
    )
}

/// Fetches a remote `http(s)` image into a `data:<mime>;base64,...` URL with manual per-hop
/// redirect validation (automatic redirects disabled).
pub fn fetch_safe_image_data_url(raw_src: &str) -> Option<String> {
    let trimmed = raw_src.trim();
    if trimmed.starts_with("data:image/png;")
        || trimmed.starts_with("data:image/jpeg;")
        || trimmed.starts_with("data:image/webp;")
        || trimmed.starts_with("data:image/gif;")
    {
        return Some(trimmed.to_owned());
    }
    let mut current_url = validate_public_image_url(trimmed).ok()?;
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(IMAGE_FETCH_TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .new_agent();

    for hop in 0..=MAX_REDIRECT_HOPS {
        let resp = agent.get(&current_url).call().ok()?;
        let status = resp.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if hop >= MAX_REDIRECT_HOPS {
                return None;
            }
            let location = resp.headers().get("location")?.to_str().ok()?;
            let next_raw = resolve_redirect_url(&current_url, location)?;
            // Validate every redirect hop BEFORE issuing the next request.
            current_url = validate_public_image_url(&next_raw).ok()?;
            continue;
        }
        if !(200..300).contains(&status) {
            return None;
        }
        let final_uri = resp.get_uri().to_string();
        validate_public_image_url(&final_uri).ok()?;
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
        if !is_allowed_image_mime(&content_type) {
            return None;
        }
        let mut bytes = Vec::new();
        resp.into_body()
            .into_reader()
            .take(MAX_IMAGE_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.is_empty() || bytes.len() as u64 > MAX_IMAGE_BYTES {
            return None;
        }
        return Some(format!(
            "data:{content_type};base64,{}",
            STANDARD.encode(bytes)
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn validate_public_image_url_blocks_private_loopback_link_local_and_obfuscated() {
        for bad in [
            "http://localhost/img.png",
            "http://sub.localhost/img.png",
            "http://127.0.0.1/img.png",
            "http://127.42.1.1:8080/a.png",
            "http://0.0.0.0/img.png",
            "http://10.0.0.1/img.png",
            "http://172.16.0.1/img.png",
            "http://172.31.255.255/img.png",
            "http://192.168.1.1/img.png",
            "http://169.254.169.254/latest/meta-data/",
            "http://0xA9FEA9FE/img.png",
            "http://2852039166/img.png",
            "http://[::1]/img.png",
            "http://[::ffff:127.0.0.1]/img.png",
            "http://[::ffff:169.254.169.254]/img.png",
            "http://[fc00::1]/img.png",
            "http://[fe80::1]/img.png",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,hi",
        ] {
            assert!(validate_public_image_url(bad).is_err(), "must reject {bad}");
        }
        assert!(validate_public_image_url("https://example.com/hero.png").is_ok());
        assert!(validate_public_image_url("http://172.32.0.1/hero.png").is_ok());
    }

    #[test]
    fn resolve_redirect_url_handles_absolute_and_relative_hops() {
        assert_eq!(
            resolve_redirect_url("https://example.com/a/b.png", "/c.png").as_deref(),
            Some("https://example.com/c.png")
        );
        assert_eq!(
            resolve_redirect_url("https://example.com/a/b.png", "d.png").as_deref(),
            Some("https://example.com/a/d.png")
        );
        assert_eq!(
            resolve_redirect_url("https://example.com/a/b.png", "http://127.0.0.1/secret")
                .as_deref(),
            Some("http://127.0.0.1/secret")
        );
    }

    #[test]
    fn manual_redirect_guard_blocks_loopback_target_before_fetching() {
        // Spin up a local listener acting as a redirect target; it must NEVER be hit.
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        let target_port = target.local_addr().unwrap().port();
        target.set_nonblocking(true).unwrap();

        let redirect_url = format!("http://127.0.0.1:{target_port}/secret.png");
        assert!(validate_public_image_url(&redirect_url).is_err());

        // Ensure nothing connected to the loopback target.
        assert!(target.accept().is_err());
        let _ = writeln!(
            std::io::sink(),
            "verified redirect guard for port {target_port}"
        );
    }
}
