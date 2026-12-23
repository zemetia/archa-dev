//! SSRF-hardened remote image fetcher shared by both the UI (`Api::import_capture_url`) and the
//! MCP agent tool (`import_capture` via `Api::call_tool`).
//!
//! Security guarantees:
//! - Automatic redirects are **disabled** (`max_redirects(0)`); every `3xx` `Location` hop is
//!   resolved and re-validated **before** issuing the next HTTP request.
//! - Uses a DNS-pinning [`PublicOnlyResolver`] implementing `ureq::unversioned::resolver::Resolver`:
//!   resolves hostnames once, rejects the connection if **any** resolved IP is private, loopback,
//!   link-local, ULA, unspecified, broadcast, or multicast, and hands the exact validated addresses
//!   to `ureq` (no second DNS lookup / no DNS rebinding window).
//! - Rejects non-`http(s)` schemes, `tauri.localhost`, `localhost`, obfuscated IPv4 literals
//!   (integer, hex, octal), and IPv4-mapped/compatible IPv6 addresses.
//! - Enforces hard limits on hop count, response body bytes, timeout, and raster-only MIME types.

use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use ureq::ResponseExt as _;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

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
    let o = ip.octets();
    let is_cgnat = o[0] == 100 && (64..=127).contains(&o[1]); // 100.64.0.0/10 (Tailscale/CGNAT)
    let is_ietf_proto = o[0] == 192 && o[1] == 0 && o[2] == 0; // 192.0.0.0/24
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || is_cgnat
        || is_ietf_proto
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

/// Returns `true` if `ip` is loopback, private (RFC1918), link-local, ULA, unspecified, broadcast,
/// or multicast.
#[must_use]
pub fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_forbidden_ipv4(v4),
        IpAddr::V6(v6) => is_forbidden_ipv6(v6),
    }
}

/// `ureq` resolver that resolves once, rejects if **any** returned IP is forbidden, and pins
/// the validated socket addresses so `ureq` connects directly without a second DNS lookup.
#[derive(Debug, Default)]
pub struct PublicOnlyResolver(DefaultResolver);

impl Resolver for PublicOnlyResolver {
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

/// Fetches a remote `http(s)` image into a `data:<mime>;base64,...` URL using DNS-pinned
/// resolution and manual per-hop redirect validation (automatic redirects disabled).
pub fn fetch_safe_image_data_url(raw_src: &str) -> Option<String> {
    let config = Config::builder()
        .timeout_global(Some(IMAGE_FETCH_TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build();
    let agent = ureq::Agent::with_parts(
        config,
        DefaultConnector::default(),
        PublicOnlyResolver::default(),
    );
    fetch_safe_image_with_validator(
        raw_src,
        &agent,
        &validate_public_image_url,
        MAX_IMAGE_BYTES,
        MAX_REDIRECT_HOPS,
    )
}

fn fetch_safe_image_with_validator(
    raw_src: &str,
    agent: &ureq::Agent,
    validate: &dyn Fn(&str) -> Result<String, String>,
    max_bytes: u64,
    max_hops: usize,
) -> Option<String> {
    let trimmed = raw_src.trim();
    if trimmed.starts_with("data:image/png;")
        || trimmed.starts_with("data:image/jpeg;")
        || trimmed.starts_with("data:image/webp;")
        || trimmed.starts_with("data:image/gif;")
    {
        return Some(trimmed.to_owned());
    }
    let mut current_url = validate(trimmed).ok()?;

    for hop in 0..=max_hops {
        let resp = agent.get(&current_url).call().ok()?;
        let status = resp.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if hop >= max_hops {
                return None;
            }
            let location = resp.headers().get("location")?.to_str().ok()?;
            let next_raw = resolve_redirect_url(&current_url, location)?;
            // Validate every redirect hop BEFORE issuing the next request.
            current_url = validate(&next_raw).ok()?;
            continue;
        }
        if !(200..300).contains(&status) {
            return None;
        }
        let final_uri = resp.get_uri().to_string();
        validate(&final_uri).ok()?;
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
            .take(max_bytes + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.is_empty() || bytes.len() as u64 > max_bytes {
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
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    const PNG_1X1: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f,
        0x15, 0xc4, 0x89,
    ];

    fn spawn_http_once(status: &str, headers: &str, body: Vec<u8>) -> (u16, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_bg = hits.clone();
        let status = status.to_owned();
        let headers = headers.to_owned();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                hits_bg.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0_u8; 1024];
                let _ = stream.read(&mut buf);
                let head = format!(
                    "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
                let _ = stream.flush();
            }
        });
        (port, hits)
    }

    fn test_agent() -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .max_redirects(0)
            .http_status_as_error(false)
            .build()
            .new_agent()
    }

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
    fn redirect_to_forbidden_host_never_sends_second_request() {
        let forbidden_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let forbidden_port = forbidden_listener.local_addr().unwrap().port();
        forbidden_listener.set_nonblocking(true).unwrap();

        let (redir_port, redir_hits) = spawn_http_once(
            "302 Found",
            &format!("Location: http://127.0.0.1:{forbidden_port}/secret.png\r\n"),
            Vec::new(),
        );
        let agent = test_agent();
        let start = format!("http://127.0.0.1:{redir_port}/start.png");
        let validator = |u: &str| {
            if u.contains(&format!(":{redir_port}/")) {
                Ok(u.to_owned())
            } else {
                Err("forbidden target".to_owned())
            }
        };

        let result = fetch_safe_image_with_validator(&start, &agent, &validator, 1024, 3);
        assert!(
            result.is_none(),
            "redirect to forbidden host must be rejected"
        );
        assert_eq!(redir_hits.load(Ordering::SeqCst), 1);
        assert!(
            forbidden_listener.accept().is_err(),
            "forbidden target must NEVER receive a request"
        );
    }

    #[test]
    fn valid_redirect_follows_within_hop_limit_and_enforces_max_hops_and_size() {
        let (final_port, _) =
            spawn_http_once("200 OK", "Content-Type: image/png\r\n", PNG_1X1.to_vec());
        let (hop1_port, _) = spawn_http_once(
            "302 Found",
            &format!("Location: http://127.0.0.1:{final_port}/img.png\r\n"),
            Vec::new(),
        );
        let agent = test_agent();
        let allow_all = |u: &str| Ok(u.to_owned());

        let data_url = fetch_safe_image_with_validator(
            &format!("http://127.0.0.1:{hop1_port}/start"),
            &agent,
            &allow_all,
            1024,
            3,
        )
        .expect("1-hop valid redirect should succeed");
        assert!(data_url.starts_with("data:image/png;base64,"));

        // Max hops = 0 rejects the same redirect.
        let (hop0_port, _) = spawn_http_once(
            "302 Found",
            &format!("Location: http://127.0.0.1:{final_port}/img.png\r\n"),
            Vec::new(),
        );
        assert!(
            fetch_safe_image_with_validator(
                &format!("http://127.0.0.1:{hop0_port}/start"),
                &agent,
                &allow_all,
                1024,
                0,
            )
            .is_none()
        );

        // Oversized response body is rejected.
        let (big_port, _) =
            spawn_http_once("200 OK", "Content-Type: image/png\r\n", vec![1_u8; 2048]);
        assert!(
            fetch_safe_image_with_validator(
                &format!("http://127.0.0.1:{big_port}/big.png"),
                &agent,
                &allow_all,
                512,
                3,
            )
            .is_none()
        );

        // SVG remote MIME is rejected (P3-9).
        let (svg_port, _) = spawn_http_once(
            "200 OK",
            "Content-Type: image/svg+xml\r\n",
            b"<svg onload=alert(1)/>".to_vec(),
        );
        assert!(
            fetch_safe_image_with_validator(
                &format!("http://127.0.0.1:{svg_port}/x.svg"),
                &agent,
                &allow_all,
                4096,
                3,
            )
            .is_none()
        );
    }

    #[test]
    fn public_only_resolver_blocks_localhost_and_forbidden_ips() {
        let resolver = PublicOnlyResolver::default();
        let cfg = Config::default();
        let uri: Uri = "http://localhost:8080/a.png".parse().unwrap();
        let timeout = NextTimeout::default();
        assert!(resolver.resolve(&uri, &cfg, timeout).is_err());

        let ip_uri: Uri = "http://127.0.0.1:8080/a.png".parse().unwrap();
        assert!(resolver.resolve(&ip_uri, &cfg, timeout).is_err());
    }
}
