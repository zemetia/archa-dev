//! Loaded, indexed glossary store: loading, lookup and category listing.
//! Ranked search lives in `search`, seed validation in `validate`.

mod search;
mod seed;
mod validate;

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use crate::error::{GlossaryError, Result};
use crate::types::{GlossaryCategoryCount, GlossaryDomain, GlossaryEntry, GlossaryListResult};

use search::SearchIndex;

/// Loaded, indexed glossary store.
#[derive(Debug)]
pub struct Glossary {
    entries: Vec<GlossaryEntry>,
    index: Vec<SearchIndex>,
    by_id: HashMap<String, usize>,
}

impl Glossary {
    /// Returns the lazily loaded embedded built-in glossary (1,100 entries).
    ///
    /// # Panics
    ///
    /// Panics if the embedded seed is invalid. The seed is compiled in and checked by
    /// `tests/seed.rs` on every CI run, so this cannot happen in a released build.
    pub fn builtin() -> &'static Self {
        static BUILTIN: OnceLock<Glossary> = OnceLock::new();
        BUILTIN.get_or_init(|| {
            Self::load_embedded().expect("embedded glossary seed must always be valid")
        })
    }

    /// Loads and validates the embedded seed JSON files compiled into the binary.
    ///
    /// # Errors
    ///
    /// Returns [`GlossaryError::Parse`] or [`GlossaryError::Validation`] if the seed is broken.
    pub fn load_embedded() -> Result<Self> {
        Self::from_files(seed::EMBEDDED_FILES)
    }

    /// Parses and validates glossary entries from `(file_name, json_text)` pairs.
    ///
    /// # Errors
    ///
    /// Returns [`GlossaryError::Parse`] for malformed JSON and [`GlossaryError::Validation`]
    /// with every problem found (not only the first) when the entries break a seed rule.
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

    /// Fetches a single entry by exact ID (surrounding whitespace ignored).
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&GlossaryEntry> {
        self.by_id.get(id.trim()).map(|&i| &self.entries[i])
    }

    /// Fetches full entries for the given IDs, preserving order, skipping unknown and
    /// repeated IDs.
    #[must_use]
    pub fn get_many(&self, ids: &[String]) -> Vec<&GlossaryEntry> {
        let mut seen = std::collections::HashSet::with_capacity(ids.len());
        ids.iter()
            .filter_map(|id| self.get(id))
            .filter(|entry| seen.insert(entry.id.as_str()))
            .collect()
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
}
