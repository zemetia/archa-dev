//! Readable steps for MCP tool calls.
//!
//! Antigravity wraps every MCP call in one generic `call_mcp_tool { ServerName, ToolName, Arguments }`, so the chat
//! would show a wall of identical `call_mcp_tool` rows. This unwraps it to the real tool and summarises the canvas
//! tools that matter most (`build`, `create_node`, `update_node`).

use serde_json::Value;

/// `call_mcp_tool` → (`ToolName`, `Arguments`); every other call is returned as is.
#[must_use]
pub fn unwrap_mcp_call<'a>(name: &'a str, input: &'a Value) -> (&'a str, &'a Value) {
    if name == "call_mcp_tool"
        && let Some(tool) = input.get("ToolName").and_then(Value::as_str)
    {
        return (tool, input.get("Arguments").unwrap_or(&Value::Null));
    }
    (name, input)
}

/// Number of nodes in a `build` tree (each node counts once, `children` nested).
fn tree_size(nodes: &[Value]) -> usize {
    nodes
        .iter()
        .map(|n| {
            1 + n
                .get("children")
                .and_then(Value::as_array)
                .map_or(0, |c| tree_size(c))
        })
        .sum()
}

/// One-line summary for the canvas tools, `None` for any other tool.
#[must_use]
pub fn canvas_summary(name: &str, input: &Value) -> Option<String> {
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    match name {
        "build" => {
            let nodes = input.get("nodes").and_then(Value::as_array)?;
            let first = nodes.first().map(|n| text(n, "name")).unwrap_or_default();
            Some(format!("build · {} nodes · {first}", tree_size(nodes)))
        }
        "create_node" => {
            let node = input.get("node")?;
            Some(format!(
                "create_node · {} {}",
                text(node, "type"),
                text(node, "name")
            ))
        }
        "update_node" => Some(format!("update_node · {}", text(input, "id"))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn unwraps_the_antigravity_envelope() {
        let input =
            json!({ "ServerName": "archadev", "ToolName": "build", "Arguments": { "nodes": [] } });
        let (name, args) = unwrap_mcp_call("call_mcp_tool", &input);
        assert_eq!(name, "build");
        assert!(args.get("nodes").is_some());
        let other = json!({ "x": 1 });
        assert_eq!(unwrap_mcp_call("create_node", &other).0, "create_node");
        assert_eq!(unwrap_mcp_call("call_mcp_tool", &other).0, "call_mcp_tool");
    }

    #[test]
    fn summarises_build_by_node_count() {
        let input = json!({ "nodes": [{ "name": "Page", "children": [{ "name": "A" }, { "name": "B", "children": [{}] }] }] });
        assert_eq!(
            canvas_summary("build", &input).unwrap(),
            "build · 4 nodes · Page"
        );
        assert_eq!(
            canvas_summary(
                "create_node",
                &json!({ "node": { "type": "rect", "name": "Box" } })
            )
            .unwrap(),
            "create_node · rect Box"
        );
        assert!(canvas_summary("inspect", &json!({})).is_none());
    }
}
