//! Seed validation: every rule is checked and every violation reported in one error.

use std::collections::{HashMap, HashSet};

use super::Glossary;
use crate::error::{GlossaryError, Result};

/// Maximum words in `short` (it is what search results and the composer tooltip show).
const MAX_SHORT_WORDS: usize = 12;

impl Glossary {
    /// Validates the loaded entries: kebab-case unique IDs, kebab-case category and
    /// subcategory, required non-empty fields, `short` word limit, `http(s)` sources,
    /// confidence values, list fields without empty or repeated items, and `related` IDs
    /// that exist and are not the entry itself.
    ///
    /// # Errors
    ///
    /// Returns [`GlossaryError::Validation`] listing every violation found.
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
                ("category", &entry.category),
                ("subcategory", &entry.subcategory),
            ] {
                if !val.is_empty() && !is_kebab_case(val) {
                    errors.push(format!("{loc}: {field} `{val}` is not valid kebab-case"));
                }
            }

            for (field, val) in [
                ("term", &entry.term),
                ("category", &entry.category),
                ("subcategory", &entry.subcategory),
                ("short", &entry.short),
                ("definition", &entry.definition),
                ("prompt_snippet", &entry.prompt_snippet),
                ("avoid", &entry.avoid),
            ] {
                if val.trim().is_empty() {
                    errors.push(format!("{loc}: missing or empty field `{field}`"));
                }
            }

            let short_words = entry.short.split_whitespace().count();
            if short_words > MAX_SHORT_WORDS {
                errors.push(format!(
                    "{loc}: `short` has {short_words} words (max {MAX_SHORT_WORDS}): `{}`",
                    entry.short
                ));
            }

            for (field, list) in [
                ("aliases", &entry.aliases),
                ("tags", &entry.tags),
                ("related", &entry.related),
                ("sources", &entry.sources),
            ] {
                check_list(&loc, field, list, &mut errors);
            }

            if entry.sources.is_empty() {
                errors.push(format!("{loc}: `sources` must contain at least one URL"));
            }
            for src in &entry.sources {
                if !(src.starts_with("http://") || src.starts_with("https://")) {
                    errors.push(format!("{loc}: invalid source URL `{src}`"));
                }
            }

            if let Some(conf) = &entry.confidence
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
}

/// Flags blank and repeated items in a list field.
fn check_list(loc: &str, field: &str, list: &[String], errors: &mut Vec<String>) {
    let mut seen = HashSet::with_capacity(list.len());
    for item in list {
        if item.trim().is_empty() {
            errors.push(format!("{loc}: `{field}` contains an empty item"));
        } else if !seen.insert(item.as_str()) {
            errors.push(format!("{loc}: `{field}` repeats `{item}`"));
        }
    }
}

fn is_kebab_case(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !s.ends_with('-')
        && !s.contains("--")
        && s.bytes()
            .all(|b| b == b'-' || b.is_ascii_lowercase() || b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::is_kebab_case;

    #[test]
    fn kebab_case_rules() {
        for ok in ["a", "btree-index", "svg-2-path"] {
            assert!(is_kebab_case(ok), "{ok}");
        }
        for bad in ["", "-a", "a-", "a--b", "Alpha", "a_b", "a b"] {
            assert!(!is_kebab_case(bad), "{bad}");
        }
    }
}
