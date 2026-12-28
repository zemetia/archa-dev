//! Built-in design, SVG, and database glossary API and MCP tools
//! (`glossary_search`, `glossary_get`, `glossary_list`).

use archa_glossary::{
    Glossary, GlossaryDomain, GlossaryEntry, GlossaryListResult, GlossarySummary,
};
use archa_tools::{ToolError, ToolInfo, ToolScope};
use serde_json::{Value, json};

use crate::{Api, Result};

const TOOL_SEARCH: &str = "glossary_search";
const TOOL_GET: &str = "glossary_get";
const TOOL_LIST: &str = "glossary_list";

/// Most summaries one `glossary_search` call hands the model (keeps the reply token-light).
const MAX_TOOL_SEARCH_LIMIT: usize = 50;
/// Most full entries one `glossary_get` call returns (each is a few hundred tokens).
const MAX_TOOL_GET_IDS: usize = 20;

pub(crate) fn is_glossary_tool(name: &str) -> bool {
    matches!(name, TOOL_SEARCH | TOOL_GET | TOOL_LIST)
}

pub(crate) fn list_tools() -> Vec<ToolInfo> {
    vec![
        ToolInfo {
            name: TOOL_SEARCH,
            description: "Search the built-in design, SVG vector, and database glossary. Returns token-light summaries (id, term, short, domain, category). Call before designing, writing SVG, or designing a DB schema to use exact terms.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "Search query (tokens matched over term, aliases, tags, category, short, definition)"
                    },
                    "domain": {
                        "type": "string",
                        "enum": ["design", "database"],
                        "description": "Optional domain filter"
                    },
                    "category": {
                        "type": "string",
                        "description": "Optional category slug (e.g. svg-vector, typography, indexing)"
                    },
                    "limit": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": MAX_TOOL_SEARCH_LIMIT,
                        "description": "Maximum number of results to return (default 20, max 50)"
                    }
                },
                "required": ["query"]
            }),
            scope: ToolScope::Global,
        },
        ToolInfo {
            name: TOOL_GET,
            description: "Fetch full glossary entries (definition, prompt_snippet, avoid, aliases, related, tags, sources) for up to 20 term IDs returned by glossary_search. Unknown IDs are skipped.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "ids": {
                        "type": "array",
                        "items": { "type": "string" },
                        "minItems": 1,
                        "maxItems": MAX_TOOL_GET_IDS,
                        "description": "Glossary term IDs to fetch"
                    }
                },
                "required": ["ids"]
            }),
            scope: ToolScope::Global,
        },
        ToolInfo {
            name: TOOL_LIST,
            description: "List glossary categories with entry counts, optionally filtered by domain (design or database).",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "domain": {
                        "type": "string",
                        "enum": ["design", "database"],
                        "description": "Optional domain filter"
                    }
                }
            }),
            scope: ToolScope::Global,
        },
    ]
}

fn parse_domain(raw: Option<&str>) -> Option<GlossaryDomain> {
    raw.and_then(GlossaryDomain::parse)
}

impl Api {
    /// Searches the embedded glossary and returns token-light summaries.
    #[must_use]
    pub fn glossary_search(
        &self,
        query: &str,
        domain: Option<&str>,
        category: Option<&str>,
        limit: Option<usize>,
    ) -> Vec<GlossarySummary> {
        Glossary::builtin().search(query, parse_domain(domain), category, limit)
    }

    /// Returns full glossary entries for the requested IDs.
    #[must_use]
    pub fn glossary_get(&self, ids: &[String]) -> Vec<GlossaryEntry> {
        Glossary::builtin()
            .get_many(ids)
            .into_iter()
            .cloned()
            .collect()
    }

    /// Lists glossary categories with counts, optionally filtered by domain.
    #[must_use]
    pub fn glossary_list(&self, domain: Option<&str>) -> GlossaryListResult {
        Glossary::builtin().list(parse_domain(domain))
    }

    pub(crate) fn call_glossary_tool(&self, name: &str, input: &Value) -> Result<Value> {
        match name {
            TOOL_SEARCH => {
                let query = input
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let domain = tool_domain(TOOL_SEARCH, input)?;
                let category = input.get("category").and_then(Value::as_str);
                let limit = input
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map_or(20, |n| usize::try_from(n).unwrap_or(usize::MAX))
                    .clamp(1, MAX_TOOL_SEARCH_LIMIT);
                let results = Glossary::builtin().search(query, domain, category, Some(limit));
                Ok(serde_json::to_value(results)?)
            }
            TOOL_GET => {
                let ids: Vec<String> = input
                    .get("ids")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                if ids.is_empty() {
                    return Err(bad_input(
                        TOOL_GET,
                        "argument `ids` must be a non-empty array of strings".to_owned(),
                    ));
                }
                if ids.len() > MAX_TOOL_GET_IDS {
                    return Err(bad_input(
                        TOOL_GET,
                        format!(
                            "at most {MAX_TOOL_GET_IDS} ids per call (got {}); split the request",
                            ids.len()
                        ),
                    ));
                }
                let entries = self.glossary_get(&ids);
                if entries.is_empty() {
                    return Err(bad_input(
                        TOOL_GET,
                        format!(
                            "no glossary entry for {}; find ids with glossary_search first",
                            ids.join(", ")
                        ),
                    ));
                }
                Ok(serde_json::to_value(entries)?)
            }
            TOOL_LIST => {
                let domain = tool_domain(TOOL_LIST, input)?;
                Ok(serde_json::to_value(Glossary::builtin().list(domain))?)
            }
            other => Err(ToolError::Unknown(other.to_owned()).into()),
        }
    }
}

fn bad_input(tool: &'static str, reason: String) -> crate::ApiError {
    ToolError::BadInput { tool, reason }.into()
}

/// Reads the optional `domain` argument; an unknown value is an error so the model learns
/// the valid ones instead of silently getting unfiltered results.
fn tool_domain(tool: &'static str, input: &Value) -> Result<Option<GlossaryDomain>> {
    match input.get("domain") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(raw)) if raw.trim().is_empty() => Ok(None),
        Some(Value::String(raw)) => GlossaryDomain::parse(raw).map(Some).ok_or_else(|| {
            bad_input(
                tool,
                format!("unknown domain `{raw}`; use \"design\" or \"database\""),
            )
        }),
        Some(_) => Err(bad_input(tool, "`domain` must be a string".to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_exposes_and_calls_glossary_tools() {
        let api = Api::in_memory().unwrap();
        let names: Vec<&str> = api.list_tools().into_iter().map(|t| t.name).collect();
        assert!(names.contains(&"glossary_search"));
        assert!(names.contains(&"glossary_get"));
        assert!(names.contains(&"glossary_list"));

        let list = api
            .call_tool(None, "glossary_list", json!({ "domain": "design" }))
            .unwrap();
        assert_eq!(list.get("total").and_then(Value::as_u64), Some(749));

        let found = api
            .call_tool(
                None,
                "glossary_search",
                json!({ "query": "linearGradient", "domain": "design", "limit": 5 }),
            )
            .unwrap();
        let arr = found.as_array().unwrap();
        assert_ne!(arr.len(), 0);
        assert_eq!(
            arr[0].get("id").and_then(Value::as_str),
            Some("svg-effect-linear-gradient")
        );

        let full = api
            .call_tool(
                None,
                "glossary_get",
                json!({ "ids": ["svg-effect-linear-gradient"] }),
            )
            .unwrap();
        let full_arr = full.as_array().unwrap();
        assert_eq!(full_arr.len(), 1);
        assert!(full_arr[0].get("prompt_snippet").is_some());
    }

    #[test]
    fn search_tool_caps_results_for_the_model() {
        let api = Api::in_memory().unwrap();
        let res = api
            .call_tool(
                None,
                "glossary_search",
                json!({ "query": "", "limit": 1000 }),
            )
            .unwrap();
        assert_eq!(res.as_array().unwrap().len(), MAX_TOOL_SEARCH_LIMIT);
        // The desktop path is not capped: the modal lists a whole domain.
        assert_eq!(
            api.glossary_search("", Some("design"), None, Some(5000))
                .len(),
            749
        );
    }

    #[test]
    fn tools_reject_unknown_domain() {
        let api = Api::in_memory().unwrap();
        for tool in ["glossary_search", "glossary_list"] {
            let err = api
                .call_tool(None, tool, json!({ "query": "wave", "domain": "art" }))
                .unwrap_err();
            assert!(
                err.to_string().contains("unknown domain `art`"),
                "{tool}: {err}"
            );
        }
        let ok = api
            .call_tool(None, "glossary_list", json!({ "domain": "Database" }))
            .unwrap();
        assert_eq!(ok.get("total").and_then(Value::as_u64), Some(351));
    }

    #[test]
    fn get_tool_bounds_and_reports_unknown_ids() {
        let api = Api::in_memory().unwrap();
        let too_many: Vec<String> = (0..=MAX_TOOL_GET_IDS).map(|i| format!("x-{i}")).collect();
        let err = api
            .call_tool(None, "glossary_get", json!({ "ids": too_many }))
            .unwrap_err();
        assert!(err.to_string().contains("at most 20 ids"), "{err}");

        let err = api
            .call_tool(None, "glossary_get", json!({ "ids": ["nope-term"] }))
            .unwrap_err();
        assert!(err.to_string().contains("nope-term"), "{err}");

        let partial = api
            .call_tool(
                None,
                "glossary_get",
                json!({ "ids": ["nope-term", "btree-index"] }),
            )
            .unwrap();
        assert_eq!(partial.as_array().unwrap().len(), 1);
    }
}
