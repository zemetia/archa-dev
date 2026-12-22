//! Atomic document mutation operations matching the Electron `@archa/schema` `Op` contract.

use archa_core::Id;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{Comment, Document, ModelError, Node, Variable};

const IMMUTABLE_KEYS: &[&str] = &["id", "type", "parentId", "children"];

/// A single mutation on a [`Document`]. Matches `@archa/schema` wire format.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Op {
    Insert {
        node: Value,
        #[serde(rename = "parentId")]
        parent_id: Id,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
    },
    Update {
        id: Id,
        patch: Map<String, Value>,
    },
    Move {
        id: Id,
        #[serde(rename = "parentId")]
        parent_id: Id,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<usize>,
    },
    Delete {
        id: Id,
    },
    SetVariable {
        variable: Variable,
    },
    DeleteVariable {
        id: String,
    },
    SetComment {
        comment: Comment,
    },
    DeleteComment {
        id: String,
    },
}

/// Result of applying a batch of [`Op`]s atomically.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ApplyResult {
    /// Inverse ops in **apply order** — passing them back to [`apply_ops`] restores the previous state.
    pub inverse: Vec<Op>,
    /// Node ids touched by the batch (plus `variable:<id>` / `comment:<id>` not tracked here).
    pub touched: Vec<String>,
}

/// Applies `ops` atomically. On error, every earlier op in the batch is rolled back.
/// Runs [`crate::run_layout`] after settling so stored and MCP-visible auto-layout coordinates stay fresh.
pub fn apply_ops(doc: &mut Document, ops: &[Op]) -> Result<ApplyResult, ModelError> {
    let mut inverse: Vec<Op> = Vec::new();
    let mut touched: Vec<String> = Vec::new();
    for (idx, op) in ops.iter().enumerate() {
        match apply_one(doc, op, &mut touched) {
            Ok(inv) => {
                // Prepend so the inverse list applies in reverse order (matching legacy TS `applyOps`).
                let mut combined = inv;
                combined.append(&mut inverse);
                inverse = combined;
            }
            Err(err) => {
                let mut rollback_touched = Vec::new();
                for inv_op in &inverse {
                    let rollback_res = apply_one(doc, inv_op, &mut rollback_touched);
                    debug_assert!(
                        rollback_res.is_ok(),
                        "apply_ops rollback failed: {rollback_res:?}"
                    );
                }
                crate::layout::run_layout(doc);
                return Err(ModelError::InvalidOp(format!("op[{idx}]: {err}")));
            }
        }
    }
    crate::layout::run_layout(doc);
    Ok(ApplyResult { inverse, touched })
}

fn push_unique(list: &mut Vec<String>, id: impl Into<String>) {
    let s = id.into();
    if !list.iter().any(|existing| existing == &s) {
        list.push(s);
    }
}

fn clamp_index(index: Option<usize>, len: usize) -> usize {
    index.map_or(len, |i| i.min(len))
}

fn is_container_type(ty: Option<&str>) -> bool {
    matches!(ty, Some("page" | "frame" | "group"))
}

fn parse_node(raw: Value) -> Result<Node, ModelError> {
    serde_json::from_value::<Node>(raw)
        .map_err(|e| ModelError::InvalidOp(format!("invalid node: {e}")))
}

fn node_to_value(node: &Node) -> Result<Value, ModelError> {
    serde_json::to_value(node).map_err(|e| ModelError::InvalidOp(format!("serialize node: {e}")))
}

fn changed_keys(prev: &Value, next: &Value) -> Map<String, Value> {
    let mut patch = Map::new();
    let Some(a) = prev.as_object() else {
        return patch;
    };
    let Some(b) = next.as_object() else {
        return patch;
    };
    for key in a.keys().chain(b.keys()) {
        if patch.contains_key(key) {
            continue;
        }
        let av = a.get(key);
        let bv = b.get(key);
        if av != bv {
            patch.insert(key.clone(), av.cloned().unwrap_or(Value::Null));
        }
    }
    patch
}

fn apply_one(
    doc: &mut Document,
    op: &Op,
    touched: &mut Vec<String>,
) -> Result<Vec<Op>, ModelError> {
    match op {
        Op::Insert {
            node,
            parent_id,
            index,
        } => apply_insert(doc, node, parent_id, *index, touched),
        Op::Update { id, patch } => apply_update(doc, id, patch, touched),
        Op::Move {
            id,
            parent_id,
            index,
        } => apply_move(doc, id, parent_id, *index, touched),
        Op::Delete { id } => apply_delete(doc, id, touched),
        Op::SetVariable { variable } => {
            if let Some(pos) = doc.variables.iter().position(|v| v.id() == variable.id()) {
                let prev = doc.variables[pos].clone();
                doc.variables[pos] = variable.clone();
                push_unique(touched, format!("variable:{}", variable.id()));
                Ok(vec![Op::SetVariable { variable: prev }])
            } else {
                let id = variable.id().to_string();
                doc.variables.push(variable.clone());
                push_unique(touched, format!("variable:{id}"));
                Ok(vec![Op::DeleteVariable { id }])
            }
        }
        Op::DeleteVariable { id } => {
            let pos = doc
                .variables
                .iter()
                .position(|v| v.id().as_str() == id.as_str())
                .ok_or_else(|| ModelError::InvalidOp(format!("variable {id} not found")))?;
            let prev = doc.variables.remove(pos);
            push_unique(touched, format!("variable:{id}"));
            Ok(vec![Op::SetVariable { variable: prev }])
        }
        Op::SetComment { comment } => {
            if let Some(pos) = doc.comments.iter().position(|c| c.id == comment.id) {
                let prev = doc.comments[pos].clone();
                doc.comments[pos] = comment.clone();
                push_unique(touched, format!("comment:{}", comment.id));
                Ok(vec![Op::SetComment { comment: prev }])
            } else {
                let id = comment.id.to_string();
                doc.comments.push(comment.clone());
                push_unique(touched, format!("comment:{id}"));
                Ok(vec![Op::DeleteComment { id }])
            }
        }
        Op::DeleteComment { id } => {
            let pos = doc
                .comments
                .iter()
                .position(|c| c.id.as_str() == id.as_str())
                .ok_or_else(|| ModelError::InvalidOp(format!("comment {id} not found")))?;
            let prev = doc.comments.remove(pos);
            push_unique(touched, format!("comment:{id}"));
            Ok(vec![Op::SetComment { comment: prev }])
        }
    }
}

fn apply_insert(
    doc: &mut Document,
    raw_node: &Value,
    parent_id: &Id,
    index: Option<usize>,
    touched: &mut Vec<String>,
) -> Result<Vec<Op>, ModelError> {
    let mut obj = raw_node
        .as_object()
        .cloned()
        .ok_or_else(|| ModelError::InvalidOp("insert node must be an object".into()))?;
    let ty = obj.get("type").and_then(Value::as_str).map(str::to_owned);
    if ty.as_deref() == Some("page") {
        return Err(ModelError::InvalidOp(
            "pages cannot be inserted as nodes".into(),
        ));
    }
    obj.insert("parentId".to_owned(), Value::String(parent_id.to_string()));
    if is_container_type(ty.as_deref()) {
        obj.insert("children".to_owned(), Value::Array(Vec::new()));
    } else {
        obj.remove("children");
    }
    let node = parse_node(Value::Object(obj))?;
    let id = node.id().clone();
    if doc.nodes.contains_key(&id) {
        return Err(ModelError::DuplicateNode(id.to_string()));
    }
    let parent = doc
        .nodes
        .get_mut(parent_id)
        .ok_or_else(|| ModelError::MissingNode(parent_id.to_string()))?;
    let children = parent
        .children_mut()
        .ok_or_else(|| ModelError::InvalidOp(format!("node {parent_id} is not a container")))?;
    let at = clamp_index(index, children.len());
    children.insert(at, id.clone());
    doc.nodes.insert(id.clone(), node);
    push_unique(touched, id.as_str());
    push_unique(touched, parent_id.as_str());
    Ok(vec![Op::Delete { id }])
}

fn apply_update(
    doc: &mut Document,
    id: &Id,
    patch: &Map<String, Value>,
    touched: &mut Vec<String>,
) -> Result<Vec<Op>, ModelError> {
    for key in patch.keys() {
        if IMMUTABLE_KEYS.contains(&key.as_str()) {
            return Err(ModelError::InvalidOp(format!(
                "{key} cannot be changed with update"
            )));
        }
    }
    let prev_node = doc
        .nodes
        .get(id)
        .ok_or_else(|| ModelError::MissingNode(id.to_string()))?;
    let prev_val = node_to_value(prev_node)?;
    let mut merged = prev_val
        .as_object()
        .cloned()
        .ok_or_else(|| ModelError::InvalidOp("node did not serialize to object".into()))?;
    for (k, v) in patch {
        if v.is_null() {
            merged.remove(k);
        } else {
            merged.insert(k.clone(), v.clone());
        }
    }
    let next_node = parse_node(Value::Object(merged))?;
    let next_val = node_to_value(&next_node)?;
    let inverse_patch = changed_keys(&prev_val, &next_val);
    doc.nodes.insert(id.clone(), next_node);
    push_unique(touched, id.as_str());
    Ok(vec![Op::Update {
        id: id.clone(),
        patch: inverse_patch,
    }])
}

fn apply_move(
    doc: &mut Document,
    id: &Id,
    parent_id: &Id,
    index: Option<usize>,
    touched: &mut Vec<String>,
) -> Result<Vec<Op>, ModelError> {
    let node = doc
        .nodes
        .get(id)
        .ok_or_else(|| ModelError::MissingNode(id.to_string()))?;
    if matches!(node, Node::Page(_)) {
        return Err(ModelError::InvalidOp("pages cannot be moved".into()));
    }
    if id == parent_id || doc.is_ancestor(id, parent_id) {
        return Err(ModelError::InvalidOp(format!(
            "cannot move node {id} into itself"
        )));
    }
    let old_parent_id = node
        .base()
        .parent_id
        .clone()
        .ok_or_else(|| ModelError::InvalidOp(format!("node {id} has no parent")))?;
    if !doc.nodes.get(parent_id).is_some_and(Node::is_container) {
        return Err(ModelError::InvalidOp(format!(
            "node {parent_id} is not a container"
        )));
    }
    let old_index =
        {
            let old_parent = doc
                .nodes
                .get_mut(&old_parent_id)
                .ok_or_else(|| ModelError::MissingNode(old_parent_id.to_string()))?;
            let children = old_parent.children_mut().ok_or_else(|| {
                ModelError::InvalidOp(format!("node {old_parent_id} is not a container"))
            })?;
            let pos = children.iter().position(|c| c == id).ok_or_else(|| {
                ModelError::ParentMismatch {
                    node: id.to_string(),
                    parent: old_parent_id.to_string(),
                }
            })?;
            children.remove(pos);
            pos
        };
    {
        let new_parent = doc
            .nodes
            .get_mut(parent_id)
            .ok_or_else(|| ModelError::MissingNode(parent_id.to_string()))?;
        let children = new_parent
            .children_mut()
            .ok_or_else(|| ModelError::InvalidOp(format!("node {parent_id} is not a container")))?;
        let at = clamp_index(index, children.len());
        children.insert(at, id.clone());
    }
    if let Some(node) = doc.nodes.get_mut(id) {
        node.base_mut().parent_id = Some(parent_id.clone());
    }
    push_unique(touched, id.as_str());
    push_unique(touched, old_parent_id.as_str());
    push_unique(touched, parent_id.as_str());
    Ok(vec![Op::Move {
        id: id.clone(),
        parent_id: old_parent_id,
        index: Some(old_index),
    }])
}

fn apply_delete(
    doc: &mut Document,
    id: &Id,
    touched: &mut Vec<String>,
) -> Result<Vec<Op>, ModelError> {
    let node = doc
        .nodes
        .get(id)
        .ok_or_else(|| ModelError::MissingNode(id.to_string()))?;
    if matches!(node, Node::Page(_)) {
        return Err(ModelError::InvalidOp(
            "pages cannot be deleted as nodes".into(),
        ));
    }
    let parent_id = node
        .base()
        .parent_id
        .clone()
        .ok_or_else(|| ModelError::InvalidOp(format!("node {id} has no parent")))?;
    let subtree_ids = doc.walk_subtree(id);
    let root_index = doc
        .nodes
        .get(&parent_id)
        .and_then(|p| p.children().iter().position(|c| c == id))
        .ok_or_else(|| ModelError::ParentMismatch {
            node: id.to_string(),
            parent: parent_id.to_string(),
        })?;
    let mut restore = Vec::with_capacity(subtree_ids.len());
    for sub_id in &subtree_ids {
        if let Some(sub) = doc.nodes.get(sub_id) {
            let sub_parent = sub
                .base()
                .parent_id
                .clone()
                .unwrap_or_else(|| parent_id.clone());
            let at = if sub_id == id {
                root_index
            } else {
                doc.nodes
                    .get(&sub_parent)
                    .and_then(|p| p.children().iter().position(|c| c == sub_id))
                    .unwrap_or(0)
            };
            restore.push(Op::Insert {
                node: node_to_value(sub)?,
                parent_id: sub_parent,
                index: Some(at),
            });
        }
    }
    if let Some(children) = doc.nodes.get_mut(&parent_id).and_then(Node::children_mut) {
        children.remove(root_index);
    }
    for sub_id in &subtree_ids {
        doc.nodes.remove(sub_id);
    }
    push_unique(touched, parent_id.as_str());
    Ok(restore)
}
