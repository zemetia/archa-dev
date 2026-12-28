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
                        "maximum": 200,
                        "description": "Maximum number of results to return (default 20)"
                    }
                },
                "required": ["query"]
            }),
            scope: ToolScope::Global,
        },
        ToolInfo {
            name: TOOL_GET,
            description: "Fetch full glossary entries (definition, prompt_snippet, avoid, aliases, related, tags, sources) for one or more term IDs returned by glossary_search.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "ids": {
                        "type": "array",
                        "items": { "type": "string" },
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
                let domain = input.get("domain").and_then(Value::as_str);
                let category = input.get("category").and_then(Value::as_str);
                let limit = input
                    .get("limit")
                    .and_then(Value::as_u64)
                    .and_then(|n| usize::try_from(n).ok());
                let results = self.glossary_search(query, domain, category, limit);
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
                    return Err(ToolError::BadInput {
                        tool: TOOL_GET,
                        reason: "argument `ids` must be a non-empty array of strings".to_owned(),
                    }
                    .into());
                }
                let entries = self.glossary_get(&ids);
                Ok(serde_json::to_value(entries)?)
            }
            TOOL_LIST => {
                let domain = input.get("domain").and_then(Value::as_str);
                let list = self.glossary_list(domain);
                Ok(serde_json::to_value(list)?)
            }
            other => Err(ToolError::Unknown(other.to_owned()).into()),
        }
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
}
