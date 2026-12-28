//! Stage 3 canvas inspection and mutation tools shared by MCP and the in-app agent.
//! `inspect` uses the exact name and output shape from the Electron app's MCP server (`packages/protocol/src/tools.ts`).
//! `get_node`, `create_node`, `update_node`, `move_node`, `delete_node`, and `duplicate_node` are additive v2 tools
//! (they do not rename or replace any Electron tool; `execute` will arrive in a later stage). See
//! `docs/knowledge/mcp-tools-stage3.md`.

use std::fmt::Write as _;

use archa_core::Id;
use archa_models::{Document, Node, Op};
use serde_json::{Map, Value, json};

use super::lenient::normalize_node;
use crate::{Result, Tool, ToolContext, ToolError};

/// Applies the lenient-input conversions (hex colours, padding / sizing shorthands) to a node or patch.
fn normalize_node_map(map: &mut Map<String, Value>) {
    let mut v = Value::Object(std::mem::take(map));
    normalize_node(&mut v);
    if let Value::Object(m) = v {
        *map = m;
    }
}

pub(super) fn bad(tool: &'static str, reason: impl Into<String>) -> ToolError {
    ToolError::BadInput {
        tool,
        reason: reason.into(),
    }
}

pub(super) fn resolve_node_ref(doc: &Document, reference: &str, tool: &'static str) -> Result<Id> {
    if let Ok(id) = Id::parse(reference)
        && doc.node(&id).is_some()
    {
        return Ok(id);
    }
    let matches = doc.find_by_name(reference);
    match matches.as_slice() {
        [one] => Ok(one.id().clone()),
        [] => Err(bad(
            tool,
            format!("no node with id or name \"{reference}\""),
        )),
        many => Err(bad(
            tool,
            format!(
                "name \"{reference}\" matches {} nodes — pass an id",
                many.len()
            ),
        )),
    }
}

pub(super) fn default_parent(doc: &Document) -> Result<Id> {
    doc.pages
        .first()
        .map(|p| p.root_id.clone())
        .ok_or_else(|| bad("canvas", "document has no pages"))
}

fn num_fmt(n: f64) -> String {
    if (n - n.round()).abs() < 1e-6 {
        format!("{n:.0}")
    } else {
        format!("{n:.1}")
    }
}

fn format_padding(p: archa_models::Padding) -> String {
    if (p.top - p.bottom).abs() < 1e-6 && (p.left - p.right).abs() < 1e-6 {
        if (p.top - p.left).abs() < 1e-6 {
            num_fmt(p.top)
        } else {
            format!("{} {}", num_fmt(p.top), num_fmt(p.left))
        }
    } else {
        format!(
            "{} {} {} {}",
            num_fmt(p.top),
            num_fmt(p.right),
            num_fmt(p.bottom),
            num_fmt(p.left)
        )
    }
}

fn format_sizing(s: archa_models::SizingMode) -> &'static str {
    match s {
        archa_models::SizingMode::Fixed => "fixed",
        archa_models::SizingMode::Hug => "hug",
        archa_models::SizingMode::Fill => "fill",
    }
}

fn format_align(a: archa_models::Align) -> &'static str {
    match a {
        archa_models::Align::Start => "start",
        archa_models::Align::Center => "center",
        archa_models::Align::End => "end",
    }
}

fn format_justify(j: archa_models::Justify) -> &'static str {
    match j {
        archa_models::Justify::Start => "start",
        archa_models::Justify::Center => "center",
        archa_models::Justify::End => "end",
        archa_models::Justify::SpaceBetween => "space-between",
        archa_models::Justify::SpaceAround => "space-around",
    }
}

fn context_of(node: &Node) -> Option<String> {
    let raw = node.base().meta.get("context")?.as_str()?.trim();
    if raw.is_empty() {
        return None;
    }
    let normalized = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.chars().count() > 400 {
        let truncated: String = normalized.chars().take(399).collect();
        Some(format!("{truncated}…"))
    } else {
        Some(normalized)
    }
}

fn node_detail_parts(doc: &Document, node: &Node) -> Vec<String> {
    let b = node.base();
    let parent_is_flow = b
        .parent_id
        .as_ref()
        .and_then(|pid| doc.node(pid))
        .is_some_and(|p| matches!(p, Node::Frame(f) if f.layout != archa_models::Layout::None))
        && !b.absolute;
    let mut parts = Vec::new();
    if !parent_is_flow && !matches!(node, Node::Page(_)) {
        parts.push(format!("at ({}, {})", num_fmt(b.x), num_fmt(b.y)));
    }
    if b.absolute {
        parts.push("absolute".to_owned());
    }
    if b.sizing.horizontal != archa_models::SizingMode::Fixed
        || b.sizing.vertical != archa_models::SizingMode::Fixed
    {
        parts.push(format!(
            "size {}/{}",
            format_sizing(b.sizing.horizontal),
            format_sizing(b.sizing.vertical)
        ));
    }
    match node {
        Node::Frame(f) => push_frame_parts(f, &mut parts),
        Node::Text(t) => {
            let preview: String = t.text.chars().take(40).collect();
            let more = if t.text.chars().count() > 40 {
                "…"
            } else {
                ""
            };
            parts.push(format!(
                "\"{}{}\" {} {}px w{}",
                preview.replace('\n', "\\n"),
                more,
                t.font_family,
                num_fmt(t.font_size),
                t.font_weight
            ));
        }
        Node::Rect(r) => {
            if r.corner_radius > 0.0 {
                parts.push(format!("r={}", num_fmt(r.corner_radius)));
            }
            if !r.visual.fills.is_empty() {
                parts.push(format!("fills={}", r.visual.fills.len()));
            }
            if !r.visual.strokes.is_empty() {
                parts.push(format!("strokes={}", r.visual.strokes.len()));
            }
        }
        Node::Image(i) => parts.push(format!("src={}", i.src)),
        _ => {}
    }
    parts
}

fn push_frame_parts(f: &archa_models::FrameNode, parts: &mut Vec<String>) {
    match f.layout {
        archa_models::Layout::None => {}
        archa_models::Layout::Row | archa_models::Layout::Column => {
            let dir = if f.layout == archa_models::Layout::Row {
                "row"
            } else {
                "col"
            };
            parts.push(format!(
                "{dir} gap {} pad {} align {} justify {}",
                num_fmt(f.gap),
                format_padding(f.padding),
                format_align(f.align),
                format_justify(f.justify)
            ));
            if f.wrap > 0 {
                let lg = f
                    .line_gap
                    .map_or_else(String::new, |v| format!(" lineGap {}", num_fmt(v)));
                let axis = if f.layout == archa_models::Layout::Row {
                    "row"
                } else {
                    "column"
                };
                parts.push(format!("grid {} per {axis}{lg}", f.wrap));
            }
        }
    }
    if !f.clip {
        parts.push("no clip".to_owned());
    }
    if !f.visual.fills.is_empty() {
        parts.push(format!("fills={}", f.visual.fills.len()));
    }
    if !f.visual.strokes.is_empty() {
        parts.push(format!("strokes={}", f.visual.strokes.len()));
    }
    if !f.visual.effects.is_empty() {
        parts.push(format!("effects={}", f.visual.effects.len()));
    }
}

fn outline_node(doc: &Document, id: &Id, depth: usize, max_depth: usize, out: &mut String) {
    let Some(node) = doc.node(id) else {
        return;
    };
    let indent = "  ".repeat(depth);
    let b = node.base();
    let mut flags = Vec::new();
    if !b.visible {
        flags.push("hidden".to_owned());
    }
    if b.locked {
        flags.push("locked".to_owned());
    }
    if (b.opacity - 1.0).abs() > 1e-4 {
        flags.push(format!("opacity={:.2}", b.opacity));
    }
    let parts = node_detail_parts(doc, node);
    let flag_str = if flags.is_empty() {
        String::new()
    } else {
        format!(" [{}]", flags.join(", "))
    };
    let extra_str = if parts.is_empty() {
        String::new()
    } else {
        format!(" · {}", parts.join(" · "))
    };
    let _ = writeln!(
        out,
        "{indent}{} \"{}\" ({}) {}×{}{flag_str}{extra_str}",
        node.type_name(),
        b.name,
        b.id,
        num_fmt(b.width),
        num_fmt(b.height)
    );
    if let Some(note) = context_of(node) {
        let _ = writeln!(out, "{indent}  context: {note}");
    }
    if depth < max_depth {
        for child in node.children() {
            outline_node(doc, child, depth + 1, max_depth, out);
        }
    } else if !node.children().is_empty() {
        let _ = writeln!(out, "{indent}  … {} children", node.children().len());
    }
}

/// Exact Electron MCP tool name: compact layer outline of a node, the current selection, or the first page.
pub struct Inspect;

impl Tool for Inspect {
    fn name(&self) -> &'static str {
        "inspect"
    }

    fn description(&self) -> &'static str {
        "Compact outline of layers as the design panel shows them: type, size, sizing, auto layout (gap/padding/align/justify), fills, strokes, effects, text and context notes people left on layers. No node = the current selection (else the page)."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "node": { "type": "string", "description": "Node id or unique name" },
                "depth": { "type": "integer", "minimum": 0, "maximum": 12, "description": "Levels of children (default 3)" }
            }
        })
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        let doc = ctx.document()?;
        let targets: Vec<Id> = match input
            .get("node")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(r) => vec![resolve_node_ref(doc, r, "inspect")?],
            None if !ctx.selection.is_empty() => ctx
                .selection
                .iter()
                .filter(|id| doc.node(id).is_some())
                .cloned()
                .collect(),
            None => vec![default_parent(doc)?],
        };
        let depth = input
            .get("depth")
            .and_then(Value::as_u64)
            .and_then(|d| usize::try_from(d.min(12)).ok())
            .unwrap_or(3);
        let mut out = String::new();
        for root_id in targets {
            outline_node(doc, &root_id, 0, depth, &mut out);
        }
        Ok(Value::String(out))
    }
}

/// Returns the full JSON of a single node by id or unique name.
pub struct GetNode;

impl Tool for GetNode {
    fn name(&self) -> &'static str {
        "get_node"
    }

    fn description(&self) -> &'static str {
        "Return the full JSON properties of a single node by id or unique name."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "Node id or unique name" }
            },
            "required": ["id"]
        })
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        let doc = ctx.document()?;
        let reference = input
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| bad("get_node", "missing `id`"))?;
        let id = resolve_node_ref(doc, reference, "get_node")?;
        let node = doc
            .node(&id)
            .ok_or_else(|| bad("get_node", format!("node {id} not found")))?;
        serde_json::to_value(node).map_err(|e| bad("get_node", e.to_string()))
    }
}

/// Inserts a new node into the document under `parent` (default: first page root).
pub struct CreateNode;

impl Tool for CreateNode {
    fn name(&self) -> &'static str {
        "create_node"
    }

    fn description(&self) -> &'static str {
        "Insert a new canvas node (frame, rect, ellipse, text, group, polygon, path, image, sticky, embed, connector) into the open document. Returns the new node id."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "node": {
                    "type": "object",
                    "description": "Node object with at least `type` and `name`; `id` is generated when omitted."
                },
                "parent": { "type": "string", "description": "Parent container id or unique name (default: page root)" },
                "index": { "type": "integer", "minimum": 0, "description": "Optional z-order insertion index" }
            },
            "required": ["node"]
        })
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        let mut node_obj = input
            .get("node")
            .and_then(Value::as_object)
            .cloned()
            .ok_or_else(|| bad("create_node", "`node` must be a JSON object"))?;
        if !node_obj.contains_key("id") {
            node_obj.insert("id".to_owned(), Value::String(Id::new().to_string()));
        }
        if !node_obj.contains_key("name") {
            let ty = node_obj
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("Layer");
            node_obj.insert("name".to_owned(), Value::String(ty.to_owned()));
        }
        normalize_node_map(&mut node_obj);
        let doc = ctx.document()?;
        let parent_id = match input
            .get("parent")
            .or_else(|| input.get("parentId"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(p) => resolve_node_ref(doc, p, "create_node")?,
            None => default_parent(doc)?,
        };
        let index = input
            .get("index")
            .and_then(Value::as_u64)
            .and_then(|i| usize::try_from(i).ok());
        let id = node_obj
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        ctx.apply_ops(&[Op::Insert {
            node: Value::Object(node_obj),
            parent_id: parent_id.clone(),
            index,
        }])?;
        Ok(json!({ "id": id, "parentId": parent_id }))
    }
}

/// Patches mutable properties of an existing node.
pub struct UpdateNode;

impl Tool for UpdateNode {
    fn name(&self) -> &'static str {
        "update_node"
    }

    fn description(&self) -> &'static str {
        "Update mutable properties (position, size, name, visible, locked, opacity, fills, strokes, effects, cornerRadius, layout, text, typography, etc.) on an existing node."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "Node id or unique name" },
                "patch": { "type": "object", "description": "Properties to update on the node" }
            },
            "required": ["id", "patch"]
        })
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        let doc = ctx.document()?;
        let reference = input
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| bad("update_node", "missing `id`"))?;
        let id = resolve_node_ref(doc, reference, "update_node")?;
        let patch: Map<String, Value> = input
            .get("patch")
            .and_then(Value::as_object)
            .cloned()
            .ok_or_else(|| bad("update_node", "`patch` must be a JSON object"))?;
        let mut patch = patch;
        normalize_node_map(&mut patch);
        ctx.apply_ops(&[Op::Update {
            id: id.clone(),
            patch,
        }])?;
        Ok(json!({ "id": id, "updated": true }))
    }
}

/// Reparents or reorders an existing node inside a container.
pub struct MoveNode;

impl Tool for MoveNode {
    fn name(&self) -> &'static str {
        "move_node"
    }

    fn description(&self) -> &'static str {
        "Move (reparent or reorder) a node into a container at an optional z-order index."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "Node id or unique name" },
                "parentId": { "type": "string", "description": "Target container id or unique name" },
                "index": { "type": "integer", "minimum": 0, "description": "Optional z-order index" }
            },
            "required": ["id", "parentId"]
        })
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        let doc = ctx.document()?;
        let reference = input
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| bad("move_node", "missing `id`"))?;
        let parent_ref = input
            .get("parentId")
            .or_else(|| input.get("parent"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| bad("move_node", "missing `parentId`"))?;
        let id = resolve_node_ref(doc, reference, "move_node")?;
        let parent_id = resolve_node_ref(doc, parent_ref, "move_node")?;
        let index = input
            .get("index")
            .and_then(Value::as_u64)
            .and_then(|i| usize::try_from(i).ok());
        ctx.apply_ops(&[Op::Move {
            id: id.clone(),
            parent_id: parent_id.clone(),
            index,
        }])?;
        Ok(json!({ "id": id, "parentId": parent_id, "index": index }))
    }
}

/// Deletes a node and its entire subtree.
pub struct DeleteNode;

impl Tool for DeleteNode {
    fn name(&self) -> &'static str {
        "delete_node"
    }

    fn description(&self) -> &'static str {
        "Delete a node and all of its descendants from the open document."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "Node id or unique name" }
            },
            "required": ["id"]
        })
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        let doc = ctx.document()?;
        let reference = input
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| bad("delete_node", "missing `id`"))?;
        let id = resolve_node_ref(doc, reference, "delete_node")?;
        ctx.apply_ops(&[Op::Delete { id: id.clone() }])?;
        Ok(json!({ "deleted": id }))
    }
}

/// Duplicates a node (and its subtree) inside the same parent, optionally offset by `(dx, dy)`.
pub struct DuplicateNode;

impl Tool for DuplicateNode {
    fn name(&self) -> &'static str {
        "duplicate_node"
    }

    fn description(&self) -> &'static str {
        "Duplicate a node and its subtree inside the same parent. Returns the new root node id."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "description": "Node id or unique name" },
                "dx": { "type": "number", "description": "Horizontal offset for the copy (default 0)" },
                "dy": { "type": "number", "description": "Vertical offset for the copy (default 0)" }
            },
            "required": ["id"]
        })
    }

    fn call(&self, ctx: &mut ToolContext, input: Value) -> Result<Value> {
        let (ops, new_root) = {
            let doc = ctx.document()?;
            let reference = input
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| bad("duplicate_node", "missing `id`"))?;
            let root_id = resolve_node_ref(doc, reference, "duplicate_node")?;
            let root = doc
                .node(&root_id)
                .ok_or_else(|| bad("duplicate_node", format!("node {root_id} not found")))?;
            if matches!(root, Node::Page(_)) {
                return Err(bad("duplicate_node", "pages cannot be duplicated"));
            }
            let parent_id = root
                .base()
                .parent_id
                .clone()
                .ok_or_else(|| bad("duplicate_node", "node has no parent"))?;
            let dx = input.get("dx").and_then(Value::as_f64).unwrap_or(0.0);
            let dy = input.get("dy").and_then(Value::as_f64).unwrap_or(0.0);
            let subtree = doc.walk_subtree(&root_id);
            let mut id_map = std::collections::BTreeMap::<Id, Id>::new();
            for old in &subtree {
                id_map.insert(old.clone(), Id::new());
            }
            let root_index = doc
                .node(&parent_id)
                .and_then(|p| p.children().iter().position(|c| c == &root_id))
                .map(|i| i + 1);
            let mut ops = Vec::with_capacity(subtree.len());
            for old in &subtree {
                let Some(node) = doc.node(old) else {
                    continue;
                };
                let mut val =
                    serde_json::to_value(node).map_err(|e| bad("duplicate_node", e.to_string()))?;
                let new_id = id_map[old].clone();
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("id".to_owned(), Value::String(new_id.to_string()));
                    if old == &root_id {
                        let x = node.base().x + dx;
                        let y = node.base().y + dy;
                        obj.insert("x".to_owned(), Value::from(x));
                        obj.insert("y".to_owned(), Value::from(y));
                    }
                }
                let target_parent = if old == &root_id {
                    parent_id.clone()
                } else {
                    node.base()
                        .parent_id
                        .as_ref()
                        .and_then(|p| id_map.get(p))
                        .cloned()
                        .unwrap_or_else(|| parent_id.clone())
                };
                ops.push(Op::Insert {
                    node: val,
                    parent_id: target_parent,
                    index: if old == &root_id { root_index } else { None },
                });
            }
            (ops, id_map[&root_id].clone())
        };
        ctx.apply_ops(&ops)?;
        Ok(json!({ "id": new_root }))
    }
}
