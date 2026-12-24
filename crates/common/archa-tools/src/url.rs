//! URL normalization & scheme allowlist shared by `archa-tools` and `archa-tauri-browser`.
//! Ported from Electron v1.20.0 `apps/desktop/src/main/browser-url.ts` with hardened scheme filtering:
//! - Windows drive paths (`C:\...`), UNC paths (`\\...`), and POSIX absolute paths (`/..`) normalize to `file://`
//!   in [`normalize_url`].
//! - Entire `127.0.0.0/8`, `localhost`, `0.0.0.0`, and `[::1]` normalize to `http://`.
//! - Bare domains (`example.com`, `example.com:8080/x`) normalize to `https://`.
//! - [`normalize_navigation_url`] (used by MCP `browser` tool, UI address bar, and `browser_navigate`) strictly
//!   allows `http:` and `https:` only — refusing control characters, backslashes in the authority,
//!   `javascript:`, `chrome:`, `edge:`, `about:`, `file:`, `data:`, `vbscript:`, `tauri:`, `tauri.localhost`
//!   (including trailing-dot forms like `tauri.localhost.`), and link-local cloud metadata `169.254.0.0/16`.
//! - [`search_url`] encodes spaces as `%20` (matching `encodeURIComponent`).

const BLOCKED_HOSTS: &[&str] = &["tauri.localhost"];

fn contains_control_chars(s: &str) -> bool {
    s.chars().any(char::is_control)
}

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

/// Parses standard dotted-quad, integer (`2852039166`), hex (`0xA9FEA9FE`), or octal (`0251.0376.0251.0376`) IPv4.
#[must_use]
pub fn parse_obfuscated_ipv4(host: &str) -> Option<std::net::Ipv4Addr> {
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
    Some(std::net::Ipv4Addr::from(val))
}

fn ipv4_from_hextets(hi: u16, lo: u16) -> std::net::Ipv4Addr {
    std::net::Ipv4Addr::new(
        (hi >> 8) as u8,
        (hi & 0xff) as u8,
        (lo >> 8) as u8,
        (lo & 0xff) as u8,
    )
}

fn is_forbidden_ipv4(ip: std::net::Ipv4Addr) -> bool {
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

fn embedded_ipv4_in_ipv6(ip: std::net::Ipv6Addr) -> Option<std::net::Ipv4Addr> {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return Some(mapped);
    }
    if let Some(compat) = ip.to_ipv4() {
        return Some(compat);
    }
    let seg = ip.segments();
    // IPv4-compatible IPv6 (`::a9fe:a9fe` / `::169.254.169.254`)
    let is_ipv4_compat =
        seg[0] == 0 && seg[1] == 0 && seg[2] == 0 && seg[3] == 0 && seg[4] == 0 && seg[5] == 0;
    // SIIT IPv4-translated (`::ffff:0:a9fe:a9fe`)
    let is_siit =
        seg[0] == 0 && seg[1] == 0 && seg[2] == 0 && seg[3] == 0 && seg[4] == 0xffff && seg[5] == 0;
    // NAT64 well-known prefix `64:ff9b::/96` (RFC 6052) and local-use `64:ff9b:1::/48` (RFC 8215)
    let is_nat64_well_known = seg[0] == 0x0064
        && seg[1] == 0xff9b
        && seg[2] == 0
        && seg[3] == 0
        && seg[4] == 0
        && seg[5] == 0;
    let is_nat64_local = seg[0] == 0x0064 && seg[1] == 0xff9b && seg[2] == 0x0001;
    if is_ipv4_compat || is_siit || is_nat64_well_known || is_nat64_local {
        return Some(ipv4_from_hextets(seg[6], seg[7]));
    }
    // 6to4 (`2002:a9fe:a9fe::/48`, RFC 3056) embeds IPv4 in segments 1..2
    if seg[0] == 0x2002 {
        return Some(ipv4_from_hextets(seg[1], seg[2]));
    }
    None
}

fn is_forbidden_ipv6(ip: std::net::Ipv6Addr) -> bool {
    let seg = ip.segments();
    if ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (seg[0] & 0xfe00) == 0xfc00 // ULA fc00::/7
        || (seg[0] & 0xffc0) == 0xfe80
    // link-local fe80::/10
    {
        return true;
    }
    if let Some(v4) = embedded_ipv4_in_ipv6(ip) {
        return is_forbidden_ipv4(v4);
    }
    // Teredo (`2001:0000::/32`, RFC 4380) embeds server IPv4 in 2..3 and XOR-inverted client IPv4 in 6..7
    if seg[0] == 0x2001 && seg[1] == 0x0000 {
        return is_forbidden_ipv4(ipv4_from_hextets(seg[2], seg[3]))
            || is_forbidden_ipv4(ipv4_from_hextets(seg[6] ^ 0xffff, seg[7] ^ 0xffff));
    }
    false
}

/// Returns `true` if `ip` is loopback, private (RFC1918), CGNAT (`100.64.0.0/10`), IETF protocol
/// (`192.0.0.0/24`), link-local (`169.254.0.0/16` / `fe80::/10`), ULA (`fc00::/7`), unspecified,
/// broadcast, multicast, or an IPv6 form embedding any forbidden IPv4 address.
#[must_use]
pub fn is_forbidden_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => is_forbidden_ipv4(v4),
        std::net::IpAddr::V6(v6) => is_forbidden_ipv6(v6),
    }
}

/// Extracts and lowercases the host component from a URL string (stripping userinfo, port, brackets,
/// and trailing dots).
#[must_use]
pub fn extract_host(url: &str) -> Option<String> {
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

/// Validates a remote public URL (or redirect hop): strictly `http:`/`https:`, blocking
/// `tauri.localhost`, `localhost`, `*.localhost`, loopback, RFC1918 private networks, CGNAT
/// (`100.64.0.0/10`), `192.0.0.0/24`, link-local, ULA, and IPv4-mapped/compatible/NAT64/6to4/Teredo
/// IPv6 encodings of forbidden IPv4 addresses.
pub fn validate_public_url(raw: &str) -> Result<String, String> {
    let normalized = normalize_navigation_url(raw)?;
    let host = extract_host(&normalized).ok_or_else(|| "URL host is empty".to_owned())?;
    if host == "localhost" || host.ends_with(".localhost") {
        return Err(format!(
            "local host \"{host}\" is not allowed for remote fetch"
        ));
    }
    if let Some(v4) = parse_obfuscated_ipv4(&host)
        && is_forbidden_ipv4(v4)
    {
        return Err(format!(
            "private/local IPv4 \"{v4}\" is not allowed for remote fetch"
        ));
    }
    if let Ok(v6) = host.parse::<std::net::Ipv6Addr>()
        && is_forbidden_ipv6(v6)
    {
        return Err(format!(
            "private/local IPv6 \"{v6}\" is not allowed for remote fetch"
        ));
    }
    Ok(normalized)
}

fn is_blocked_metadata_ip(host: &str) -> bool {
    if let Some(v4) = parse_obfuscated_ipv4(host) {
        return v4.is_link_local();
    }
    if let Ok(v6) = host.parse::<std::net::Ipv6Addr>() {
        if let Some(v4) = embedded_ipv4_in_ipv6(v6) {
            return v4.is_link_local();
        }
        let seg = v6.segments();
        // Teredo (`2001:0000::/32`, RFC 4380) embeds server IPv4 in 2..3 and XOR-inverted client IPv4 in 6..7
        if seg[0] == 0x2001 && seg[1] == 0x0000 {
            return ipv4_from_hextets(seg[2], seg[3]).is_link_local()
                || ipv4_from_hextets(seg[6] ^ 0xffff, seg[7] ^ 0xffff).is_link_local();
        }
    }
    false
}

/// Normalizes a URL, domain, localhost (`127.0.0.0/8`), or local path (`C:\...`, `\\...`, `/...`).
/// Refuses dangerous schemes (`javascript:`, `chrome:`, `edge:`, `about:`, `data:`, `vbscript:`, `tauri:`).
pub fn normalize_url(input: &str) -> Result<String, String> {
    let u = input.trim();
    if u.is_empty() {
        return Err("url is empty".to_owned());
    }
    if let Some(file_url) = path_to_file_url(u) {
        return Ok(file_url);
    }
    if is_local_host(u) {
        return Ok(format!("http://{u}"));
    }
    if let Some((scheme, rest)) = u.split_once(':') {
        let valid_scheme = !scheme.is_empty()
            && scheme.as_bytes()[0].is_ascii_alphabetic()
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'.' || b == b'-');
        if valid_scheme {
            // "example.com:8080/x" is host:port, not a URL scheme.
            let is_port = rest.chars().next().is_some_and(|c| c.is_ascii_digit());
            if is_port {
                return Ok(format!("https://{u}"));
            }
            let lower = scheme.to_ascii_lowercase();
            return match lower.as_str() {
                "http" | "https" | "file" => Ok(u.to_owned()),
                _ => Err(format!(
                    "\"{lower}:\" URLs are not allowed — use http(s) only"
                )),
            };
        }
    }
    Ok(format!("https://{u}"))
}

/// Strict allowlist for agent/tool/UI navigation: `http:` and `https:` only, rejecting `file:`, `data:`,
/// `javascript:`, `chrome:`, `edge:`, `about:`, `vbscript:`, `tauri:`, and `tauri.localhost`.
pub fn normalize_navigation_url(input: &str) -> Result<String, String> {
    if contains_control_chars(input) {
        return Err("URL must not contain control characters".to_owned());
    }
    let u = input.trim();
    if u.is_empty() {
        return Err("url is empty".to_owned());
    }
    // Reject raw OS file paths before normalising.
    if path_to_file_url(u).is_some() {
        return Err("\"file:\" URLs are not allowed — use http(s) only".to_owned());
    }
    // Reject scheme-relative / backslash authority tricks such as `http:\tauri.localhost`.
    if u.contains('\\') {
        return Err("URL must not contain backslashes".to_owned());
    }
    let normalized = normalize_url(u)?;
    let Some((scheme, rest)) = normalized.split_once(':') else {
        return Err("invalid URL".to_owned());
    };
    let lower_scheme = scheme.to_ascii_lowercase();
    if lower_scheme != "http" && lower_scheme != "https" {
        return Err(format!(
            "\"{lower_scheme}:\" URLs are not allowed — use http(s) only"
        ));
    }
    if !rest.starts_with("//") {
        return Err("URL must include authority (`//host`)".to_owned());
    }
    let after_slashes = &rest[2..];
    let host_port = after_slashes
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let authority = host_port.rsplit_once('@').map_or(host_port, |(_, h)| h);
    let raw_host = if let Some(ipv6) = authority.strip_prefix('[') {
        ipv6.split(']').next().unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    let host = raw_host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return Err("URL host is empty".to_owned());
    }
    if BLOCKED_HOSTS.contains(&host.as_str()) {
        return Err(format!("host \"{host}\" is not allowed"));
    }
    if is_blocked_metadata_ip(&host) {
        return Err(format!(
            "link-local metadata host \"{host}\" (169.254.0.0/16) is not allowed"
        ));
    }
    Ok(normalized)
}

/// Address bar input: anything that does not look like an address becomes a web search.
/// Dangerous schemes (e.g. `javascript:`) are returned as an error instead of silently executing or searching.
pub fn address_to_url(input: &str) -> Result<String, String> {
    let u = input.trim();
    if u.is_empty() {
        return Err("url is empty".to_owned());
    }
    let looks_like_address = !u.contains(char::is_whitespace)
        && (u.contains('.')
            || u.contains(':')
            || u.contains('/')
            || u.contains('\\')
            || u.eq_ignore_ascii_case("localhost"));
    if looks_like_address {
        normalize_navigation_url(u)
    } else {
        Ok(search_url(u, false))
    }
}

/// Google search URL; spaces are encoded as `%20` (matching JS `encodeURIComponent`).
#[must_use]
pub fn search_url(query: &str, images: bool) -> String {
    let encoded: String = query
        .trim()
        .bytes()
        .flat_map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                vec![b as char]
            }
            other => format!("%{other:02X}").chars().collect(),
        })
        .collect();
    let suffix = if images { "&udm=2" } else { "" };
    format!("https://www.google.com/search?q={encoded}{suffix}")
}

fn path_to_file_url(u: &str) -> Option<String> {
    let bytes = u.as_bytes();
    // Windows drive letter path: `C:\foo` or `C:/foo`
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        let slash = u.replace('\\', "/");
        return Some(format!("file:///{slash}"));
    }
    // Windows UNC path: `\\server\share`
    if let Some(rest) = u.strip_prefix("\\\\") {
        let slash = rest.replace('\\', "/");
        return Some(format!("file://{slash}"));
    }
    // POSIX absolute path: `/foo/bar` (not protocol-relative `//example.com`)
    if u.starts_with('/') && !u.starts_with("//") {
        return Some(format!("file://{u}"));
    }
    None
}

fn is_ipv4_loopback(host: &str) -> bool {
    let mut parts = host.split('.');
    let (Some(a), Some(b), Some(c), Some(d), None) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return false;
    };
    a == "127" && b.parse::<u8>().is_ok() && c.parse::<u8>().is_ok() && d.parse::<u8>().is_ok()
}

fn is_local_host(u: &str) -> bool {
    let lower = u.to_ascii_lowercase();
    let host_port = lower.split(['/', '?', '#']).next().unwrap_or_default();
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or_default()
    } else {
        host_port.split(':').next().unwrap_or_default()
    };
    host == "localhost" || host == "0.0.0.0" || host == "::1" || is_ipv4_loopback(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_localhost_loopback_and_bare_domains() {
        assert_eq!(
            normalize_url("localhost:3000").unwrap(),
            "http://localhost:3000"
        );
        assert_eq!(
            normalize_url("127.0.0.1:8080/app").unwrap(),
            "http://127.0.0.1:8080/app"
        );
        assert_eq!(
            normalize_url("127.42.99.7:5173/test").unwrap(),
            "http://127.42.99.7:5173/test"
        );
        assert_eq!(normalize_url("[::1]:3000").unwrap(), "http://[::1]:3000");
        assert_eq!(normalize_url("example.com").unwrap(), "https://example.com");
        assert_eq!(
            normalize_url("example.com:8080/path").unwrap(),
            "https://example.com:8080/path"
        );
    }

    #[test]
    fn converts_windows_and_posix_paths_to_file_urls() {
        assert_eq!(
            normalize_url(r"C:\Users\me\index.html").unwrap(),
            "file:///C:/Users/me/index.html"
        );
        assert_eq!(
            normalize_url(r"\\server\share\page.html").unwrap(),
            "file://server/share/page.html"
        );
        assert_eq!(
            normalize_url("/tmp/test.html").unwrap(),
            "file:///tmp/test.html"
        );
    }

    #[test]
    fn refuses_disallowed_schemes_case_insensitively() {
        for bad in [
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "vbscript:msgbox(1)",
            "chrome://settings",
            "edge://settings",
            "about:blank",
            "about:srcdoc",
            "data:text/html,<script>alert(1)</script>",
            "tauri://localhost",
            "   ",
        ] {
            assert!(normalize_url(bad).is_err(), "should reject: {bad}");
        }
    }

    #[test]
    fn navigation_url_allows_only_http_and_https_and_blocks_tauri_localhost() {
        assert_eq!(
            normalize_navigation_url("https://example.com").unwrap(),
            "https://example.com"
        );
        assert_eq!(
            normalize_navigation_url("localhost:3000").unwrap(),
            "http://localhost:3000"
        );
        for bad in [
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "file:///C:/Windows/System32",
            r"C:\Windows\System32",
            "data:text/html,hi",
            "about:blank",
            "chrome://flags",
            "edge://settings",
            "tauri://localhost",
            "http://tauri.localhost/index.html",
            "https://tauri.localhost/",
            "http://tauri.localhost./index.html",
            "https://tauri.localhost.",
            r"http:\tauri.localhost",
            "http:\ttauri.localhost",
            "http://169.254.169.254/latest/meta-data/",
            "http://169.254.0.1/",
            "http://2852039166/",
            "http://0xA9FEA9FE/",
            "http://0251.0376.0251.0376/",
            "http://[::ffff:a9fe:a9fe]/",
            "http://[::ffff:169.254.169.254]/",
            "http://[::a9fe:a9fe]/",
            "http://[::169.254.169.254]/",
            "http://[64:ff9b::a9fe:a9fe]/",
            "http://[64:ff9b::169.254.169.254]/",
            "http://[64:ff9b:1::a9fe:a9fe]/",
            "http://[::ffff:0:a9fe:a9fe]/",
            "http://[2002:a9fe:a9fe::]/",
            "http://[2001:0:a9fe:a9fe::]/",
            "http://[2001:0::5601:5601]/",
        ] {
            assert!(
                normalize_navigation_url(bad).is_err(),
                "navigation should reject: {bad}"
            );
        }
        // Legitimate public IPv6 and NAT64 non-link-local addresses stay allowed.
        assert_eq!(
            normalize_navigation_url("http://[64:ff9b::93.184.216.34]/").unwrap(),
            "http://[64:ff9b::93.184.216.34]/"
        );
        assert_eq!(
            normalize_navigation_url("http://[::1]:3000/").unwrap(),
            "http://[::1]:3000/"
        );
    }

    #[test]
    fn search_url_uses_percent_20_not_plus() {
        assert_eq!(
            search_url("rust tauri browser", false),
            "https://www.google.com/search?q=rust%20tauri%20browser"
        );
        assert_eq!(
            search_url("design logo", true),
            "https://www.google.com/search?q=design%20logo&udm=2"
        );
    }

    #[test]
    fn address_bar_distinguishes_urls_queries_and_bad_schemes() {
        assert_eq!(
            address_to_url("example.com").unwrap(),
            "https://example.com"
        );
        assert_eq!(address_to_url("localhost").unwrap(), "http://localhost");
        assert_eq!(
            address_to_url("rust tauri browser").unwrap(),
            "https://www.google.com/search?q=rust%20tauri%20browser"
        );
        assert!(address_to_url("javascript:alert(1)").is_err());
        assert!(address_to_url("file:///etc/passwd").is_err());
    }
}
