//! Scrubs CLI stderr before it is shown in the UI: API keys, tokens and the user's home path.

const PREFIXES: [&str; 9] = [
    "sk-",
    "sk_",
    "ghp_",
    "gho_",
    "ghu_",
    "github_pat_",
    "xox",
    "AIza",
    "AKIA",
];
const SENSITIVE_KEYS: [&str; 7] = [
    "key",
    "token",
    "secret",
    "password",
    "passwd",
    "authorization",
    "credential",
];
const HOME_MARKERS: [&str; 5] = ["\\Users\\", "/Users/", "/home/", "/Users\\", "\\home\\"];
const MASK: &str = "[redacted]";

fn is_sensitive_key(key: &str) -> bool {
    let key = key.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '-');
    let lower = key.to_ascii_lowercase();
    !lower.is_empty() && SENSITIVE_KEYS.iter().any(|k| lower.contains(k))
}

fn looks_secret(core: &str) -> bool {
    if PREFIXES.iter().any(|p| core.starts_with(p)) && core.len() >= 8 {
        return true;
    }
    core.len() >= 32
        && core
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && core.chars().any(|c| c.is_ascii_digit())
}

fn is_edge(c: char) -> bool {
    matches!(
        c,
        '"' | '\'' | '(' | ')' | ',' | ';' | '[' | ']' | '{' | '}'
    )
}

/// Redacts one whitespace-free token; `after_bearer` is true when the previous token was `Bearer`.
fn redact_token(tok: &str, after_bearer: bool) -> String {
    let core = tok.trim_matches(is_edge);
    if core.is_empty() {
        return tok.to_owned();
    }
    let start = tok.find(core).unwrap_or(0);
    let (lead, trail) = (&tok[..start], &tok[start + core.len()..]);
    let masked = if after_bearer || looks_secret(core) {
        Some(MASK.to_owned())
    } else if let Some((k, v)) = core.split_once('=').or_else(|| core.split_once(':')) {
        let sep = &core[k.len()..=k.len()];
        let v_core = v.trim_matches(is_edge);
        (!v_core.is_empty() && (is_sensitive_key(k) || looks_secret(v_core)))
            .then(|| format!("{k}{sep}{MASK}"))
    } else {
        None
    };
    masked.map_or_else(|| tok.to_owned(), |m| format!("{lead}{m}{trail}"))
}

/// Replaces the user name in `C:\Users\<name>`, `/Users/<name>` and `/home/<name>` with `~`.
fn redact_home(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    'outer: while !rest.is_empty() {
        for marker in HOME_MARKERS {
            if rest.len() >= marker.len()
                && rest.is_char_boundary(marker.len())
                && rest[..marker.len()].eq_ignore_ascii_case(marker)
            {
                let after = &rest[marker.len()..];
                let end = after.find(['\\', '/', '"', '\'']).unwrap_or(after.len());
                out.push_str(marker);
                out.push('~');
                rest = &after[end..];
                continue 'outer;
            }
        }
        let c = rest.chars().next().unwrap_or(' ');
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// Masks secrets and the home directory in `text`; line structure is preserved.
#[must_use]
pub fn redact(text: &str) -> String {
    let text = redact_home(text);
    let mut out = String::with_capacity(text.len());
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let mut bearer = false;
        for piece in line.split_inclusive([' ', ',']) {
            let (tok, sep) = match piece.char_indices().last() {
                Some((i, c @ (' ' | ','))) => (&piece[..i], &piece[i..i + c.len_utf8()]),
                _ => (piece, ""),
            };
            out.push_str(&redact_token(tok, bearer));
            out.push_str(sep);
            bearer = tok.eq_ignore_ascii_case("bearer");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn masks_keys_tokens_and_bearer() {
        let r = redact(
            "auth failed: token sk-ant-abc123def456 and Bearer eyJhbGciOi.abc\nANTHROPIC_API_KEY=hunter2 next",
        );
        assert!(!r.contains("sk-ant"), "{r}");
        assert!(!r.contains("eyJhbGci"), "{r}");
        assert!(!r.contains("hunter2"), "{r}");
        assert!(r.contains("ANTHROPIC_API_KEY=[redacted]"), "{r}");
        assert!(r.contains("auth failed"), "{r}");
        assert_eq!(r.lines().count(), 2);
    }

    #[test]
    fn masks_json_style_secret_and_long_opaque_values() {
        let r =
            redact(r#"{"access_token":"abcdef","note":"ok"} 0123456789abcdef0123456789abcdef01"#);
        assert!(!r.contains("abcdef\""), "{r}");
        assert!(!r.contains("0123456789abcdef0123"), "{r}");
        assert!(r.contains("note"), "{r}");
    }

    #[test]
    fn hides_the_user_name_in_home_paths() {
        let r = redact(r"cannot read C:\Users\PT GAR\.claude\x.json and /home/bob/.config/a");
        assert!(!r.contains("PT GAR") && !r.contains("bob"), "{r}");
        assert!(r.contains(r"C:\Users\~\.claude"), "{r}");
        assert!(r.contains("/home/~/.config"), "{r}");
    }

    #[test]
    fn leaves_plain_messages_alone() {
        let m = "Not logged in · Please run /login (exit code 1)";
        assert_eq!(redact(m), m);
    }
}
