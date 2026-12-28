use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use crate::error::{GlossaryError, Result};
use crate::types::{
    GlossaryCategoryCount, GlossaryDomain, GlossaryEntry, GlossaryListResult, GlossarySummary,
};

const MAX_SEARCH_LIMIT: usize = 200;
const DEFAULT_SEARCH_LIMIT: usize = 20;

const EMBEDDED_FILES: &[(&str, &str)] = &[
    ("db-indexing.json", include_str!("../data/db-indexing.json")),
    (
        "db-keys-constraints.json",
        include_str!("../data/db-keys-constraints.json"),
    ),
    (
        "db-migrations-ops.json",
        include_str!("../data/db-migrations-ops.json"),
    ),
    ("db-modeling.json", include_str!("../data/db-modeling.json")),
    (
        "db-naming-conventions.json",
        include_str!("../data/db-naming-conventions.json"),
    ),
    (
        "db-normalization.json",
        include_str!("../data/db-normalization.json"),
    ),
    (
        "db-nosql-models.json",
        include_str!("../data/db-nosql-models.json"),
    ),
    (
        "db-query-performance.json",
        include_str!("../data/db-query-performance.json"),
    ),
    ("db-scaling.json", include_str!("../data/db-scaling.json")),
    (
        "db-schema-patterns.json",
        include_str!("../data/db-schema-patterns.json"),
    ),
    (
        "db-transactions.json",
        include_str!("../data/db-transactions.json"),
    ),
    (
        "design-accessibility.json",
        include_str!("../data/design-accessibility.json"),
    ),
    (
        "design-color.json",
        include_str!("../data/design-color.json"),
    ),
    (
        "design-components.json",
        include_str!("../data/design-components.json"),
    ),
    (
        "design-composition.json",
        include_str!("../data/design-composition.json"),
    ),
    (
        "design-image-gen.json",
        include_str!("../data/design-image-gen.json"),
    ),
    (
        "design-layout-grid.json",
        include_str!("../data/design-layout-grid.json"),
    ),
    (
        "design-motion.json",
        include_str!("../data/design-motion.json"),
    ),
    (
        "design-social-graphics.json",
        include_str!("../data/design-social-graphics.json"),
    ),
    (
        "design-spacing-hierarchy.json",
        include_str!("../data/design-spacing-hierarchy.json"),
    ),
    (
        "design-styles.json",
        include_str!("../data/design-styles.json"),
    ),
    (
        "design-svg-effects.json",
        include_str!("../data/design-svg-effects.json"),
    ),
    (
        "design-svg-fundamentals.json",
        include_str!("../data/design-svg-fundamentals.json"),
    ),
    (
        "design-svg-icons.json",
        include_str!("../data/design-svg-icons.json"),
    ),
    (
        "design-svg-prompting.json",
        include_str!("../data/design-svg-prompting.json"),
    ),
    (
        "design-svg-shapes-waves.json",
        include_str!("../data/design-svg-shapes-waves.json"),
    ),
    (
        "design-systems.json",
        include_str!("../data/design-systems.json"),
    ),
    (
        "design-typography.json",
        include_str!("../data/design-typography.json"),
    ),
    (
        "design-ux-interaction.json",
        include_str!("../data/design-ux-interaction.json"),
    ),
];

/// Pre-lowercased fields for fast ranked search.
#[derive(Debug)]
struct SearchIndex {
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
    fn from_entry(entry: &GlossaryEntry) -> Self {
        Self {
            id: entry.id.to_ascii_lowercase(),
            term: entry.term.to_ascii_lowercase(),
            aliases: entry
                .aliases
                .iter()
                .map(|a| a.to_ascii_lowercase())
                .collect(),
            tags: entry.tags.iter().map(|t| t.to_ascii_lowercase()).collect(),
            category: entry.category.to_ascii_lowercase(),
            subcategory: entry.subcategory.to_ascii_lowercase(),
            short: entry.short.to_ascii_lowercase(),
            definition: entry.definition.to_ascii_lowercase(),
        }
    }

    fn score_token(&self, token: &str) -> u32 {
        let mut s = 0;
        if self.id == token {
            s += 100;
        } else if self.id.contains(token) {
            s += 35;
        }
        if self.term == token {
            s += 90;
        } else if self.term.starts_with(token) {
            s += 60;
        } else if self.term.contains(token) {
            s += 30;
        }
        if self.aliases.iter().any(|a| a == token) {
            s += 50;
        } else if self.aliases.iter().any(|a| a.contains(token)) {
            s += 20;
        }
        if self.tags.iter().any(|t| t == token) {
            s += 25;
        } else if self.tags.iter().any(|t| t.contains(token)) {
            s += 12;
        }
        if self.category.contains(token) || self.subcategory.contains(token) {
            s += 10;
        }
        if self.short.contains(token) {
            s += 8;
        }
        if self.definition.contains(token) {
            s += 4;
        }
        s
    }

    fn score_query(&self, raw_query: &str, tokens: &[String]) -> u32 {
        let mut total = 0;
        let mut matched = 0usize;
        if !raw_query.is_empty() {
            if self.term == raw_query || self.id == raw_query {
                total += 160;
            } else if self.term.contains(raw_query) {
                total += 70;
            } else if self.aliases.iter().any(|a| a == raw_query) {
                total += 80;
            }
        }
        for tok in tokens {
            let s = self.score_token(tok);
            if s > 0 {
                total += s;
                matched += 1;
            }
        }
        if matched == 0 && total == 0 {
            return 0;
        }
        if matched == tokens.len() && !tokens.is_empty() {
            total += 40;
        }
        let bonus = u32::try_from(matched).unwrap_or(u32::MAX);
        total + bonus.saturating_mul(15)
    }
}

/// Loaded, indexed glossary store.
#[derive(Debug)]
pub struct Glossary {
    entries: Vec<GlossaryEntry>,
    index: Vec<SearchIndex>,
    by_id: HashMap<String, usize>,
}

impl Glossary {
    /// Returns the lazily loaded embedded built-in glossary (1,100 entries).
    pub fn builtin() -> &'static Self {
        static BUILTIN: OnceLock<Glossary> = OnceLock::new();
        BUILTIN.get_or_init(|| {
            Self::load_embedded().expect("embedded glossary seed must always be valid")
        })
    }

    /// Loads and validates the embedded seed JSON files compiled into the binary.
    pub fn load_embedded() -> Result<Self> {
        Self::from_files(EMBEDDED_FILES)
    }

    /// Parses and validates glossary entries from `(file_name, json_text)` pairs.
    pub fn from_files(files: &[(&str, &str)]) -> Result<Self> {
        let mut entries = Vec::new();
        for (file, raw) in files {
            let parsed: Vec<GlossaryEntry> =
                serde_json::from_str(raw).map_err(|source| GlossaryError::Parse {
                    file: (*file).to_owned(),
                    source,
                })?;
            entries.extend(parsed);
        }
        let glossary = Self::build(entries);
        glossary.validate()?;
        Ok(glossary)
    }

    fn build(entries: Vec<GlossaryEntry>) -> Self {
        let mut by_id = HashMap::with_capacity(entries.len());
        let mut index = Vec::with_capacity(entries.len());
        for (i, entry) in entries.iter().enumerate() {
            by_id.entry(entry.id.clone()).or_insert(i);
            index.push(SearchIndex::from_entry(entry));
        }
        Self {
            entries,
            index,
            by_id,
        }
    }

    /// Validates unique kebab-case IDs, required fields, `short` word limit, source URLs, and `related` links.
    pub fn validate(&self) -> Result<()> {
        let mut errors = Vec::new();
        let mut seen: HashMap<&str, usize> = HashMap::with_capacity(self.entries.len());

        for (idx, entry) in self.entries.iter().enumerate() {
            let loc = format!("entry[{idx}] ({})", entry.id);

            if !is_kebab_case(&entry.id) {
                errors.push(format!("{loc}: id `{}` is not valid kebab-case", entry.id));
            }
            if let Some(prev) = seen.insert(entry.id.as_str(), idx) {
                errors.push(format!(
                    "{loc}: duplicate id `{}` (already at index {prev})",
                    entry.id
                ));
            }

            for (field, val) in [
                ("term", entry.term.as_str()),
                ("category", entry.category.as_str()),
                ("subcategory", entry.subcategory.as_str()),
                ("short", entry.short.as_str()),
                ("definition", entry.definition.as_str()),
                ("prompt_snippet", entry.prompt_snippet.as_str()),
                ("avoid", entry.avoid.as_str()),
            ] {
                if val.trim().is_empty() {
                    errors.push(format!("{loc}: missing or empty field `{field}`"));
                }
            }

            let short_words = entry.short.split_whitespace().count();
            if short_words > 12 {
                errors.push(format!(
                    "{loc}: `short` has {short_words} words (max 12): `{}`",
                    entry.short
                ));
            }

            if entry.sources.is_empty() {
                errors.push(format!("{loc}: `sources` must contain at least one URL"));
            }
            for src in &entry.sources {
                if !(src.starts_with("http://") || src.starts_with("https://")) {
                    errors.push(format!("{loc}: invalid source URL `{src}`"));
                }
            }

            if let Some(ref conf) = entry.confidence
                && !matches!(conf.as_str(), "high" | "medium" | "low")
            {
                errors.push(format!("{loc}: invalid confidence `{conf}`"));
            }
        }

        for entry in &self.entries {
            for rel in &entry.related {
                if rel == &entry.id {
                    errors.push(format!(
                        "entry ({}): self-referencing related id `{rel}`",
                        entry.id
                    ));
                } else if !self.by_id.contains_key(rel.as_str()) {
                    errors.push(format!("entry ({}): dangling related id `{rel}`", entry.id));
                }
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(GlossaryError::Validation(errors))
        }
    }

    /// Total number of entries in the glossary.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the glossary has no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns all entries in load order.
    #[must_use]
    pub fn entries(&self) -> &[GlossaryEntry] {
        &self.entries
    }

    /// Fetches a single entry by exact ID.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&GlossaryEntry> {
        self.by_id.get(id.trim()).map(|&i| &self.entries[i])
    }

    /// Fetches full entries for the given IDs, preserving order and skipping unknown IDs.
    #[must_use]
    pub fn get_many(&self, ids: &[String]) -> Vec<&GlossaryEntry> {
        ids.iter().filter_map(|id| self.get(id)).collect()
    }

    /// Lists categories with entry counts, optionally filtered by domain.
    #[must_use]
    pub fn list(&self, domain: Option<GlossaryDomain>) -> GlossaryListResult {
        let mut counts: BTreeMap<(GlossaryDomain, &str), usize> = BTreeMap::new();
        let mut total = 0usize;
        for entry in &self.entries {
            if domain.is_some_and(|d| d != entry.domain) {
                continue;
            }
            total += 1;
            *counts
                .entry((entry.domain, entry.category.as_str()))
                .or_insert(0) += 1;
        }
        let categories = counts
            .into_iter()
            .map(|((d, cat), count)| GlossaryCategoryCount {
                domain: d,
                category: cat.to_owned(),
                count,
            })
            .collect();
        GlossaryListResult { total, categories }
    }

    /// Searches entries with weighted token ranking, returning token-light summaries.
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
            .clamp(1, MAX_SEARCH_LIMIT);
        let category_filter = category
            .map(|c| c.trim().to_ascii_lowercase())
            .filter(|c| !c.is_empty());
        let raw_query = query.trim().to_ascii_lowercase();
        let tokens = tokenize(&raw_query);

        if tokens.is_empty() {
            let mut items: Vec<&GlossaryEntry> = self
                .entries
                .iter()
                .filter(|e| matches_filters(e, domain, category_filter.as_deref()))
                .collect();
            items.sort_by(|a, b| a.term.cmp(&b.term));
            return items
                .into_iter()
                .take(max_items)
                .map(GlossarySummary::from)
                .collect();
        }

        let mut scored: Vec<(u32, usize)> = Vec::new();
        for (idx, entry) in self.entries.iter().enumerate() {
            if !matches_filters(entry, domain, category_filter.as_deref()) {
                continue;
            }
            let score = self.index[idx].score_query(&raw_query, &tokens);
            if score > 0 {
                scored.push((score, idx));
            }
        }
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
    if domain.is_some_and(|d| d != entry.domain) {
        return false;
    }
    if let Some(cat) = category
        && !entry.category.eq_ignore_ascii_case(cat)
    {
        return false;
    }
    true
}

fn tokenize(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            cur.push(ch);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn is_kebab_case(s: &str) -> bool {
    if s.is_empty() || s.starts_with('-') || s.ends_with('-') {
        return false;
    }
    let mut prev_hyphen = false;
    for b in s.bytes() {
        if b == b'-' {
            if prev_hyphen {
                return false;
            }
            prev_hyphen = true;
        } else if b.is_ascii_lowercase() || b.is_ascii_digit() {
            prev_hyphen = false;
        } else {
            return false;
        }
    }
    true
}
