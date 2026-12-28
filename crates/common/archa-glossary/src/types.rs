use serde::{Deserialize, Serialize};

/// Top-level glossary domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GlossaryDomain {
    Design,
    Database,
}

impl GlossaryDomain {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Design => "design",
            Self::Database => "database",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "design" => Some(Self::Design),
            "database" => Some(Self::Database),
            _ => None,
        }
    }
}

/// Full glossary entry stored in the embedded seed JSON files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossaryEntry {
    pub id: String,
    pub term: String,
    pub aliases: Vec<String>,
    pub domain: GlossaryDomain,
    pub category: String,
    pub subcategory: String,
    pub short: String,
    pub definition: String,
    pub prompt_snippet: String,
    pub avoid: String,
    pub related: Vec<String>,
    pub tags: Vec<String>,
    pub sources: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<String>,
}

/// Token-light summary returned by `glossary_search`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossarySummary {
    pub id: String,
    pub term: String,
    pub short: String,
    pub domain: GlossaryDomain,
    pub category: String,
}

impl From<&GlossaryEntry> for GlossarySummary {
    fn from(entry: &GlossaryEntry) -> Self {
        Self {
            id: entry.id.clone(),
            term: entry.term.clone(),
            short: entry.short.clone(),
            domain: entry.domain,
            category: entry.category.clone(),
        }
    }
}

/// Entry count for a single `(domain, category)` pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossaryCategoryCount {
    pub domain: GlossaryDomain,
    pub category: String,
    pub count: usize,
}

/// Result returned by `glossary_list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossaryListResult {
    pub total: usize,
    pub categories: Vec<GlossaryCategoryCount>,
}
