//! `build`: create a whole subtree (many nodes, nested) in ONE call and one undo step.
//!
//! One `create_node` per element makes an agent pay a full model round trip per node (seconds each, minutes for a
//! page). `build` takes the tree the way the Electron `execute` API did: a node with `children`, nested to any depth.

use archa_core::Id;
use archa_models::Op;
use serde_json::{Map, Value, json};

use super::canvas::{bad, default_parent, resolve_node_ref};
use super::lenient::normalize_node;
use crate::{Result, Tool, ToolContext};

/// Most nodes one call may create. A full landing page is well under this; more means a runaway generation.
const MAX_NODES: usize = 500;

pub struct Build;

impl Tool for Build {
    fn name(&self) -> &'static str {
        "build"
    }

    fn description(&self) -> &'static str {
        "Create many nodes in ONE call (one undo step): `nodes` is a list of node objects, each with optional `children` (nested to any depth). \
Use it for every page, section, card row or button group instead of one create_node per element; plan the tree, then send it whole. \
Node: { type: frame|rect|ellipse|text|…, name, … }. Frame: layout row|column, gap, padding (16, [12,20] or {top,right,bottom,left}), align/justify start|center|end, \
sizing { horizontal, vertical } of fixed|hug|fill (or one word for both), width, height, x/y (top level only), cornerRadius, fills, strokes. \
Text: text, fontSize, fontWeight, fontFamily, textSizing auto-width|auto-height, fills (text has no colour without fills). \
Colours: \"#rrggbb\" (or #rgb / #rrggbbaa) anywhere a colour goes: fills [\"#fff\"], strokes [\"#ddd\"], effects[].color. \
Buttons: frame layout row, align center, justify center, padding [12,20], cornerRadius, fills, with a text child. \
Returns the new ids as [name, id] pairs in creation order."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "nodes": {
                    "type": "array",
                    "items": { "type": "object", "description": "A node with optional `children`: [node, …] (same shape, nested)." },
                    "description": "Top-level nodes to create, in z-order (first = bottom)."
                },
                "parent": { "type": "string", "description": "Parent container id or unique name (default: the page root)." }
            },
            "required": ["nodes"]
        })
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        let roots = input
            .get("nodes")
            .and_then(Value::as_array)
            .filter(|a| !a.is_empty())
            .ok_or_else(|| bad("build", "`nodes` must be a non-empty array of node objects"))?;
        let doc = ctx.document()?;
        let parent = match input
            .get("parent")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(p) => resolve_node_ref(doc, p, "build")?,
            None => default_parent(doc)?,
        };

        let mut ops = Vec::new();
        let mut created = Vec::new();
        for root in roots {
            flatten(root, &parent, &mut ops, &mut created)?;
        }
        ctx.apply_ops(&ops)?;
        Ok(json!({ "created": created.len(), "nodes": created }))
    }
}

/// Depth-first (parents before children) so every `Insert` finds its parent already in the document.
fn flatten(tree: &Value, parent: &Id, ops: &mut Vec<Op>, created: &mut Vec<Value>) -> Result<()> {
    if ops.len() >= MAX_NODES {
        return Err(bad(
            "build",
            format!("more than {MAX_NODES} nodes in one call; split it into sections"),
        ));
    }
    let mut node: Map<String, Value> = tree
        .as_object()
        .cloned()
        .ok_or_else(|| bad("build", "every node must be a JSON object"))?;
    let children = match node.remove("children") {
        Some(Value::Array(c)) => c,
        Some(Value::Null) | None => Vec::new(),
        Some(_) => return Err(bad("build", "`children` must be an array of nodes")),
    };
    let id = Id::new();
    node.insert("id".to_owned(), Value::String(id.to_string()));
    let ty = node
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("layer")
        .to_owned();
    let name = node
        .entry("name")
        .or_insert_with(|| Value::String(ty))
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let mut node = Value::Object(node);
    normalize_node(&mut node);
    ops.push(Op::Insert {
        node,
        parent_id: parent.clone(),
        index: None,
    });
    created.push(json!([name, id.to_string()]));
    for child in &children {
        flatten(child, &id, ops, created)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use archa_models::Document;

    use super::*;

    fn context() -> ToolContext {
        ToolContext::new(Document::new("Test"))
    }

    fn tree() -> Value {
        json!({
            "nodes": [{
                "type": "frame", "name": "Page", "layout": "column", "gap": 24, "padding": 32,
                "sizing": "hug", "width": 800, "fills": ["#ffffff"],
                "children": [
                    { "type": "text", "name": "Title", "text": "Hello", "fontSize": 32 },
                    { "type": "frame", "name": "Row", "layout": "row", "gap": 16, "children": [
                        { "type": "frame", "name": "Button 1", "layout": "row", "padding": [12, 20],
                          "fills": ["#5b5bd6"], "children": [{ "type": "text", "name": "Label 1", "text": "One" }] },
                        { "type": "frame", "name": "Button 2", "layout": "row", "padding": [12, 20],
                          "fills": ["#5b5bd6"], "children": [{ "type": "text", "name": "Label 2", "text": "Two" }] }
                    ] }
                ]
            }]
        })
    }

    #[test]
    fn builds_a_nested_tree_in_one_call_with_hex_colours() {
        let mut ctx = context();
        let out = Build.call(&mut ctx, tree()).unwrap();
        assert_eq!(out["created"], 7);
        let doc = ctx.document().unwrap();
        for name in ["Page", "Title", "Row", "Button 1", "Label 2"] {
            assert_eq!(doc.find_by_name(name).len(), 1, "{name}");
        }
        let button = doc.find_by_name("Button 1")[0].clone();
        let row = doc.find_by_name("Row")[0].clone();
        assert!(row.children().iter().any(|c| c == button.id()));
        assert_eq!(button.children().len(), 1);
    }

    #[test]
    fn one_call_is_one_undo_step_and_failures_change_nothing() {
        let mut ctx = context();
        Build.call(&mut ctx, tree()).unwrap();
        assert_eq!(ctx.inverse_ops.len(), 7);
        let mut other = context();
        let bad_tree = json!({ "nodes": [{ "type": "frame", "name": "Ok" }, { "type": "nonsense", "name": "Bad" }] });
        assert!(Build.call(&mut other, bad_tree).is_err());
        assert_eq!(other.document().unwrap().find_by_name("Ok").len(), 0);
    }

    #[test]
    fn rejects_empty_input_and_runaway_trees() {
        let mut ctx = context();
        assert!(Build.call(&mut ctx, json!({ "nodes": [] })).is_err());
        let many: Vec<Value> = (0..=MAX_NODES)
            .map(|i| json!({ "type": "rect", "name": format!("r{i}") }))
            .collect();
        assert!(Build.call(&mut ctx, json!({ "nodes": many })).is_err());
    }
}
