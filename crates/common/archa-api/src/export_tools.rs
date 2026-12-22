//! Export MCP tools hosted in `archa-api` (matching Electron 1.20.0 tool names exactly).
//! Errors return immediately with no retry or fallback.

use archa_core::Id;
use archa_tools::{ToolError, ToolInfo, ToolScope, doc_property};
use serde_json::{Value, json};

use crate::{Api, Result};

const EXPORT_SVG: &str = "export_svg";

pub(crate) fn is_export_tool(name: &str) -> bool {
    name == EXPORT_SVG
}

pub(crate) fn list() -> Vec<ToolInfo> {
    vec![ToolInfo {
        name: EXPORT_SVG,
        description: "SVG markup of a node and its subtree.",
        input_schema: json!({
            "type": "object",
            "properties": {
                "node": { "type": "string", "description": "Node id or unique name" },
                "doc": doc_property(),
            },
            "required": ["node"],
        }),
        scope: ToolScope::Document,
    }]
}

impl Api {
    pub(crate) fn call_export_tool(
        &self,
        name: &str,
        input: &Value,
        doc_ref: Option<&str>,
    ) -> Result<Value> {
        match name {
            EXPORT_SVG => self.tool_export_svg(input, doc_ref),
            other => Err(ToolError::Unknown(other.to_owned()).into()),
        }
    }

    fn tool_export_svg(&self, input: &Value, doc_ref: Option<&str>) -> Result<Value> {
        let node_ref = input
            .get("node")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ToolError::BadInput {
                tool: EXPORT_SVG,
                reason: "missing `node`".to_owned(),
            })?;
        let doc_id = self.resolve_document(doc_ref)?;
        let doc = self.get_document(&doc_id)?;
        let node_id = if let Ok(id) = Id::parse(node_ref)
            && doc.node(&id).is_some()
        {
            id
        } else {
            let matches = doc.find_by_name(node_ref);
            match matches.as_slice() {
                [one] => one.id().clone(),
                [] => {
                    return Err(ToolError::BadInput {
                        tool: EXPORT_SVG,
                        reason: format!("no node with id or name \"{node_ref}\""),
                    }
                    .into());
                }
                many => {
                    return Err(ToolError::BadInput {
                        tool: EXPORT_SVG,
                        reason: format!(
                            "name \"{node_ref}\" matches {} nodes — pass an id",
                            many.len()
                        ),
                    }
                    .into());
                }
            }
        };
        let svg = archa_export::svg::render_node(&doc, &node_id)?;
        Ok(Value::String(svg))
    }
}
