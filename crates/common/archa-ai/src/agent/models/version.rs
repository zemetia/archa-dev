//! Dotted version parsing and comparison for CLI versions (`2.1.337 (Claude Code)`, `1.6.4`).

/// First dotted number run in `raw` (`"2.1.337 (Claude Code)"` gives `[2, 1, 337]`).
#[must_use]
pub fn parse_version(raw: &str) -> Option<Vec<u64>> {
    raw.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .find(|tok| tok.contains('.') && tok.chars().any(|c| c.is_ascii_digit()))
        .map(|tok| {
            tok.trim_matches('.')
                .split('.')
                .map(|n| n.parse::<u64>().unwrap_or(0))
                .collect()
        })
}

/// The first dotted version in `raw`, as text.
#[must_use]
pub fn version_text(raw: &str) -> Option<String> {
    parse_version(raw).map(|v| v.iter().map(u64::to_string).collect::<Vec<_>>().join("."))
}

/// `true` when `installed` is older than `min`. Unparseable input never claims "older".
#[must_use]
pub fn is_older(installed: &str, min: &str) -> bool {
    let (Some(mut a), Some(mut b)) = (parse_version(installed), parse_version(min)) else {
        return false;
    };
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    a < b
}
