//! Weighted token ranking over pre-lowercased entry fields.

use super::Glossary;
use crate::types::{GlossaryDomain, GlossaryEntry, GlossarySummary};

/// Default number of results when the caller passes no limit.
pub(super) const DEFAULT_SEARCH_LIMIT: usize = 20;

/// Tokens shorter than this only count on exact field matches: a substring test for
/// `"a"` or `"x"` would match nearly every definition and drown the real hits.
const MIN_SUBSTRING_TOKEN_LEN: usize = 2;

/// Pre-lowercased fields for fast ranked search.
#[derive(Debug)]
pub(super) struct SearchIndex {
    id: String,
    term: String,
    aliases: Vec<String>,
    tags: Vec<String>,
    category: String,
    subcategory: String,
    short: String,
    definition: String,
}

impl SearchIndex {
    pub(super) fn from_entry(entry: &GlossaryEntry) -> Self {
        let lower = |s: &String| s.to_ascii_lowercase();
        Self {
            id: lower(&entry.id),
            term: lower(&entry.term),
            aliases: entry.aliases.iter().map(lower).collect(),
            tags: entry.tags.iter().map(lower).collect(),
            category: lower(&entry.category),
            subcategory: lower(&entry.subcategory),
            short: lower(&entry.short),
            definition: lower(&entry.definition),
        }
    }

    fn score_token(&self, token: &str) -> u32 {
        let substr = token.len() >= MIN_SUBSTRING_TOKEN_LEN;
        let contains = |field: &str| substr && field.contains(token);
        let mut s = 0;
        if self.id == token {
            s += 100;
        } else if contains(&self.id) {
            s += 35;
        }
        if self.term == token {
            s += 90;
        } else if substr && self.term.starts_with(token) {
            s += 60;
        } else if contains(&self.term) {
            s += 30;
        }
        if self.aliases.iter().any(|a| a == token) {
            s += 50;
        } else if self.aliases.iter().any(|a| contains(a)) {
            s += 20;
        }
        if self.tags.iter().any(|t| t == token) {
            s += 25;
        } else if self.tags.iter().any(|t| contains(t)) {
            s += 12;
        }
        if contains(&self.category) || contains(&self.subcategory) {
            s += 10;
        }
        if contains(&self.short) {
            s += 8;
        }
        if contains(&self.definition) {
            s += 4;
        }
        s
    }

    /// Scores an entry for a normalized query (`raw_query` lowercased with single spaces,
    /// `tokens` deduplicated). Returns 0 when nothing matches.
    pub(super) fn score_query(&self, raw_query: &str, tokens: &[String]) -> u32 {
        let mut total = 0;
        let mut matched = 0u32;
        for tok in tokens {
            let s = self.score_token(tok);
            if s > 0 {
                total += s;
                matched += 1;
            }
        }
        if matched == 0 {
            return 0;
        }
        // Whole-phrase bonus: exact term/id beats an exact alias beats a term containing it.
        if self.term == raw_query || self.id == raw_query {
            total += 160;
        } else if self.aliases.iter().any(|a| a == raw_query) {
            total += 80;
        } else if raw_query.len() >= MIN_SUBSTRING_TOKEN_LEN && self.term.contains(raw_query) {
            total += 70;
        }
        if matched as usize == tokens.len() {
            total += 40;
        }
        total + matched * 15
    }
}

impl Glossary {
    /// Searches entries with weighted token ranking, returning token-light summaries.
    ///
    /// An empty query lists the filtered entries alphabetically by term. `limit` defaults to
    /// 20 and is clamped to `1..=len()`; callers that hand results to a model should apply
    /// their own tighter cap.
    #[must_use]
    pub fn search(
        &self,
        query: &str,
        domain: Option<GlossaryDomain>,
        category: Option<&str>,
        limit: Option<usize>,
    ) -> Vec<GlossarySummary> {
        let max_items = limit
            .unwrap_or(DEFAULT_SEARCH_LIMIT)
            .clamp(1, self.entries.len().max(1));
        let category_filter = category.map(str::trim).filter(|c| !c.is_empty());
        let raw_query = normalize_query(query);
        let tokens = tokenize(&raw_query);
        let keep = |e: &GlossaryEntry| matches_filters(e, domain, category_filter);

        if tokens.is_empty() {
            let mut items: Vec<&GlossaryEntry> = self.entries.iter().filter(|e| keep(e)).collect();
            items.sort_by(|a, b| a.term.cmp(&b.term));
            return items
                .into_iter()
                .take(max_items)
                .map(GlossarySummary::from)
                .collect();
        }

        let mut scored: Vec<(u32, usize)> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| keep(e))
            .filter_map(|(idx, _)| {
                let score = self.index[idx].score_query(&raw_query, &tokens);
                (score > 0).then_some((score, idx))
            })
            .collect();
        scored.sort_by(|(sa, ia), (sb, ib)| {
            sb.cmp(sa)
                .then_with(|| self.entries[*ia].term.cmp(&self.entries[*ib].term))
        });
        scored
            .into_iter()
            .take(max_items)
            .map(|(_, idx)| GlossarySummary::from(&self.entries[idx]))
            .collect()
    }
}

fn matches_filters(
    entry: &GlossaryEntry,
    domain: Option<GlossaryDomain>,
    category: Option<&str>,
) -> bool {
    domain.is_none_or(|d| d == entry.domain)
        && category.is_none_or(|c| entry.category.eq_ignore_ascii_case(c))
}

/// Lowercases and collapses whitespace so `"  B-Tree   Index "` equals `"b-tree index"`.
fn normalize_query(query: &str) -> String {
    query
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Splits on anything but ASCII alphanumerics and `-`, dropping repeats (order kept) so
/// `"wave wave"` does not score twice.
fn tokenize(input: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tok in input
        .split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-'))
        .map(|t| t.trim_matches('-'))
        .filter(|t| !t.is_empty())
    {
        if !out.iter().any(|t| t == tok) {
            out.push(tok.to_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenize_splits_dedupes_and_trims_hyphens() {
        assert_eq!(tokenize("b-tree index"), ["b-tree", "index"]);
        assert_eq!(tokenize("wave, wave! -wave-"), ["wave"]);
        assert_eq!(tokenize("  --  "), Vec::<String>::new());
    }

    #[test]
    fn normalize_query_collapses_whitespace() {
        assert_eq!(normalize_query("  B-Tree \t  Index "), "b-tree index");
        assert_eq!(normalize_query("   "), "");
    }
}
