//! URL normalization ported from Electron v1.20.0 `apps/desktop/src/main/browser-url.ts`.

const ALLOWED_SCHEMES: &[&str] = &["http", "https", "file", "about", "data"];

/// Normalizes user/agent URL input:
/// - `localhost:3000` -> `http://localhost:3000`
/// - `example.com` -> `https://example.com`
/// - refuses `javascript:` and other non-allowlisted schemes.
pub fn normalize_url(input: &str) -> Result<String, String> {
    let u = input.trim();
    if u.is_empty() {
        return Err("url is empty".to_owned());
    }
    if u.starts_with('/') && !u.starts_with("//") {
        return Ok(format!("file://{u}"));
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
            if ALLOWED_SCHEMES.contains(&lower.as_str()) {
                return Ok(u.to_owned());
            }
            return Err(format!(
                "\"{lower}:\" URLs are not allowed — use http(s), file or about:blank"
            ));
        }
    }
    Ok(format!("https://{u}"))
}

/// Address bar input: anything that does not look like an address becomes a web search.
#[must_use]
pub fn address_to_url(input: &str) -> String {
    let u = input.trim();
    let looks_like_address = !u.contains(char::is_whitespace)
        && (u.contains('.')
            || u.contains(':')
            || u.contains('/')
            || u.contains('\\')
            || u.eq_ignore_ascii_case("localhost"));
    if looks_like_address {
        normalize_url(u).unwrap_or_else(|_| search_url(u, false))
    } else {
        search_url(u, false)
    }
}

/// Google search URL; `images` opens the Images tab.
#[must_use]
pub fn search_url(query: &str, images: bool) -> String {
    let encoded: String = query
        .trim()
        .bytes()
        .flat_map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                vec![b as char]
            }
            b' ' => vec!['+'],
            other => format!("%{other:02X}").chars().collect(),
        })
        .collect();
    let suffix = if images { "&udm=2" } else { "" };
    format!("https://www.google.com/search?q={encoded}{suffix}")
}

fn is_local_host(u: &str) -> bool {
    let lower = u.to_ascii_lowercase();
    for prefix in ["localhost", "127.0.0.1", "0.0.0.0", "[::1]"] {
        if let Some(rest) = lower.strip_prefix(prefix)
            && (rest.is_empty()
                || rest.starts_with(':')
                || rest.starts_with('/')
                || rest.starts_with('?')
                || rest.starts_with('#'))
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_localhost_and_bare_domains() {
        assert_eq!(
            normalize_url("localhost:3000").unwrap(),
            "http://localhost:3000"
        );
        assert_eq!(
            normalize_url("127.0.0.1:8080/app").unwrap(),
            "http://127.0.0.1:8080/app"
        );
        assert_eq!(normalize_url("example.com").unwrap(), "https://example.com");
        assert_eq!(
            normalize_url("example.com:8080/path").unwrap(),
            "https://example.com:8080/path"
        );
        assert_eq!(normalize_url("about:blank").unwrap(), "about:blank");
    }

    #[test]
    fn refuses_disallowed_schemes() {
        assert!(normalize_url("javascript:alert(1)").is_err());
        assert!(normalize_url("vbscript:msgbox(1)").is_err());
        assert!(normalize_url("   ").is_err());
    }

    #[test]
    fn address_bar_distinguishes_urls_and_queries() {
        assert_eq!(address_to_url("example.com"), "https://example.com");
        assert_eq!(address_to_url("localhost"), "http://localhost");
        assert_eq!(
            address_to_url("rust tauri browser"),
            "https://www.google.com/search?q=rust+tauri+browser"
        );
    }
}
