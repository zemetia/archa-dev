use std::collections::BTreeMap;

use archa_core::Id;
use serde::{Deserialize, Serialize};

use crate::{Comment, ModelError, Node, Variable};

/// Format version of the `.archa` document model this crate reads and writes (the Electron app's `FORMAT_VERSION`).
pub const FORMAT_VERSION: u32 = 5;

/// `createdWith` written into documents made by this app.
#[must_use]
pub fn created_with() -> String {
    format!("archadev-tauri@{}", env!("CARGO_PKG_VERSION"))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DocumentMeta {
    pub id: Id,
    pub name: String,
    pub format_version: u32,
    pub created_with: String,
}

/// A page: a named root node (a `page` node) whose children are the page's top-level nodes (frames, slides, ...).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PageRef {
    pub id: Id,
    pub name: String,
    pub root_id: Id,
}

/// A whole document, same JSON shape as the Electron app's `DocumentData` (a flat `nodes` map keyed by node id).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Document {
    pub meta: DocumentMeta,
    pub pages: Vec<PageRef>,
    pub nodes: BTreeMap<Id, Node>,
    #[serde(default)]
    pub variables: Vec<Variable>,
    #[serde(default)]
    pub comments: Vec<Comment>,
}

/// Row shown in document lists: no body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct DocumentSummary {
    pub id: Id,
    pub name: String,
    /// Where it lives: the v2 store, or a `.archa` file of the old app (opened read-only).
    pub source: DocumentSource,
    /// File path for `legacy` documents.
    pub path: Option<String>,
    pub pages: u32,
    /// Loaded in the running workspace (opened or created in this process).
    pub open: bool,
    /// Changed since it was opened or saved (only a legacy or unsaved copy can be dirty; the store saves on change).
    pub dirty: bool,
    /// Unix seconds.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub modified_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "lowercase")]
pub enum DocumentSource {
    Store,
    Legacy,
}

impl Document {
    /// An empty document: one page ("Page 1") with an empty root.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        let root = Id::new();
        let page = Id::new();
        let mut nodes = BTreeMap::new();
        nodes.insert(root.clone(), Node::page(root.clone(), "Page 1"));
        Self {
            meta: DocumentMeta {
                id: Id::new(),
                name: name.into(),
                format_version: FORMAT_VERSION,
                created_with: created_with(),
            },
            pages: vec![PageRef {
                id: page,
                name: "Page 1".into(),
                root_id: root,
            }],
            nodes,
            variables: Vec::new(),
            comments: Vec::new(),
        }
    }

    #[must_use]
    pub fn id(&self) -> &Id {
        &self.meta.id
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.meta.name
    }

    #[must_use]
    pub fn node(&self, id: &Id) -> Option<&Node> {
        self.nodes.get(id)
    }

    pub fn node_mut(&mut self, id: &Id) -> Option<&mut Node> {
        self.nodes.get_mut(id)
    }

    /// Returns `true` when `ancestor` is strictly above `id` in the parent chain.
    #[must_use]
    pub fn is_ancestor(&self, ancestor: &Id, id: &Id) -> bool {
        let mut cursor = self.nodes.get(id).and_then(|n| n.base().parent_id.as_ref());
        let mut guard = self.nodes.len();
        while let Some(parent) = cursor {
            if parent == ancestor {
                return true;
            }
            if guard == 0 {
                break;
            }
            guard -= 1;
            cursor = self
                .nodes
                .get(parent)
                .and_then(|n| n.base().parent_id.as_ref());
        }
        false
    }

    /// Nodes in the subtree rooted at `id` in pre-order (parent before children).
    #[must_use]
    pub fn walk_subtree(&self, id: &Id) -> Vec<Id> {
        let mut out = Vec::new();
        let mut stack = vec![id.clone()];
        while let Some(next) = stack.pop() {
            if let Some(node) = self.nodes.get(&next) {
                out.push(next);
                for child in node.children().iter().rev() {
                    stack.push(child.clone());
                }
            }
        }
        out
    }

    /// All nodes whose layer name matches `name` exactly.
    #[must_use]
    pub fn find_by_name(&self, name: &str) -> Vec<&Node> {
        self.nodes
            .values()
            .filter(|n| n.base().name == name)
            .collect()
    }

    /// The top-level nodes of a page (children of its root) that are frames: artboards / slides.
    #[must_use]
    pub fn frames(&self) -> Vec<&Node> {
        self.pages
            .iter()
            .filter_map(|p| self.nodes.get(&p.root_id))
            .flat_map(|root| root.children().iter().filter_map(|c| self.nodes.get(c)))
            .filter(|n| matches!(n, Node::Frame(_)))
            .collect()
    }

    /// Every problem found (empty = consistent): page roots exist and are pages, children exist and point back.
    #[must_use]
    pub fn problems(&self) -> Vec<ModelError> {
        let mut out = Vec::new();
        if self.meta.name.trim().is_empty() {
            out.push(ModelError::EmptyName);
        }
        if self.meta.format_version == 0 || self.meta.format_version > FORMAT_VERSION {
            out.push(ModelError::UnsupportedVersion(self.meta.format_version));
        }
        for p in &self.pages {
            match self.nodes.get(&p.root_id) {
                None => out.push(ModelError::MissingNode(p.root_id.to_string())),
                Some(Node::Page(_)) => {}
                Some(_) => out.push(ModelError::RootNotPage(p.root_id.to_string())),
            }
        }
        for (key, node) in &self.nodes {
            if key != node.id() {
                out.push(ModelError::KeyMismatch {
                    key: key.to_string(),
                    id: node.id().to_string(),
                });
            }
            for child in node.children() {
                match self.nodes.get(child) {
                    None => out.push(ModelError::MissingNode(child.to_string())),
                    Some(c) if c.base().parent_id.as_ref() != Some(key) => {
                        out.push(ModelError::ParentMismatch {
                            node: child.to_string(),
                            parent: key.to_string(),
                        });
                    }
                    Some(_) => {}
                }
            }
        }
        out
    }

    /// Structural checks; the first problem as an error.
    pub fn validate(&self) -> Result<(), ModelError> {
        self.problems().into_iter().next().map_or(Ok(()), Err)
    }

    /// Number of nodes in the subtree under `id`, `id` included (0 when it does not exist).
    #[must_use]
    pub fn subtree_size(&self, id: &Id) -> usize {
        let mut count = 0;
        let mut stack = vec![id];
        while let Some(next) = stack.pop() {
            if let Some(node) = self.nodes.get(next) {
                count += 1;
                stack.extend(node.children());
            }
        }
        count
    }

    /// The list row for this document (`open` and `dirty` are the caller's to set).
    #[must_use]
    pub fn summary(
        &self,
        source: DocumentSource,
        path: Option<String>,
        modified_at: i64,
    ) -> DocumentSummary {
        DocumentSummary {
            id: self.meta.id.clone(),
            name: self.meta.name.clone(),
            source,
            path,
            pages: u32::try_from(self.pages.len()).unwrap_or(u32::MAX),
            open: false,
            dirty: false,
            modified_at,
        }
    }
}
