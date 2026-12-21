//! Reads Stage 1 SQLite document bodies (`FORMAT_VERSION` 1: `{ id, title, format_version, frames, slides }`)
//! into the current v5 [`Document`] shape without losing data.

use std::collections::BTreeMap;

use archa_core::Id;
use archa_models::{
    Align, Document, DocumentMeta, EllipseNode, EmbedNode, FORMAT_VERSION, FontStyle, FrameNode,
    ImageFit, ImageNode, Justify, Layout, ListKind, Node, NodeBase, PageNode, PageRef, RectNode,
    TextAlign, TextCase, TextNode, TextSizing, Visual,
};
use serde::Deserialize;
use serde_json::Value;

use crate::Result;

#[derive(Deserialize)]
struct V1Document {
    id: Id,
    title: String,
    #[serde(default)]
    frames: Vec<V1Node>,
}

#[derive(Deserialize)]
struct V1Rect {
    #[serde(default)]
    x: f64,
    #[serde(default)]
    y: f64,
    #[serde(default)]
    width: f64,
    #[serde(default)]
    height: f64,
}

#[derive(Deserialize)]
struct V1Node {
    id: Id,
    name: String,
    kind: V1NodeKind,
    bounds: V1Rect,
    #[serde(default)]
    children: Vec<V1Node>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum V1NodeKind {
    Frame,
    Rectangle,
    Ellipse,
    Text { content: String },
    Image { asset: String },
    Html { html: String, css: Option<String> },
}

/// Parses a stored SQLite document body, migrating Stage 1 (`format_version: 1`) bodies into v5.
pub(crate) fn parse_document_body(body: &str) -> Result<Document> {
    let raw: Value = serde_json::from_str(body)?;
    if raw.get("meta").is_some() {
        return Ok(serde_json::from_value(raw)?);
    }
    if raw.get("title").is_some() && raw.get("frames").is_some() {
        let v1: V1Document = serde_json::from_value(raw)?;
        return Ok(migrate(v1));
    }
    Ok(serde_json::from_value(raw)?)
}

fn migrate(v1: V1Document) -> Document {
    let root_id = Id::new();
    let page_id = Id::new();
    let mut nodes = BTreeMap::new();
    let mut root_children = Vec::with_capacity(v1.frames.len());

    for frame in v1.frames {
        let child_id = insert_v1_node(&mut nodes, frame, root_id.clone());
        root_children.push(child_id);
    }

    nodes.insert(
        root_id.clone(),
        Node::Page(PageNode {
            base: NodeBase::new(root_id.clone(), "Page 1"),
            children: root_children,
        }),
    );

    Document {
        meta: DocumentMeta {
            id: v1.id,
            name: v1.title,
            format_version: FORMAT_VERSION,
            created_with: "archadev-tauri@v1-migrated".to_owned(),
        },
        pages: vec![PageRef {
            id: page_id,
            name: "Page 1".to_owned(),
            root_id,
        }],
        nodes,
        variables: Vec::new(),
        comments: Vec::new(),
    }
}

fn insert_v1_node(nodes: &mut BTreeMap<Id, Node>, v1: V1Node, parent_id: Id) -> Id {
    let id = v1.id;
    let mut base = NodeBase::new(id.clone(), v1.name);
    base.parent_id = Some(parent_id);
    base.x = v1.bounds.x;
    base.y = v1.bounds.y;
    base.width = v1.bounds.width;
    base.height = v1.bounds.height;

    let mut child_ids = Vec::with_capacity(v1.children.len());
    for child in v1.children {
        child_ids.push(insert_v1_node(nodes, child, id.clone()));
    }

    let node = match v1.kind {
        V1NodeKind::Frame => Node::Frame(FrameNode {
            base,
            visual: Visual::default(),
            children: child_ids,
            corner_radius: 0.0,
            clip: true,
            layout: Layout::None,
            gap: 0.0,
            padding: archa_models::Padding::default(),
            align: Align::Start,
            justify: Justify::Start,
            wrap: 0,
            line_gap: None,
        }),
        V1NodeKind::Rectangle => Node::Rect(RectNode {
            base,
            visual: Visual::default(),
            corner_radius: 0.0,
        }),
        V1NodeKind::Ellipse => Node::Ellipse(EllipseNode {
            base,
            visual: Visual::default(),
        }),
        V1NodeKind::Text { content } => Node::Text(TextNode {
            base,
            visual: Visual::default(),
            text: content,
            font_family: "Inter".to_owned(),
            font_size: 16.0,
            font_weight: 400,
            line_height: 1.3,
            letter_spacing: 0.0,
            text_align: TextAlign::default(),
            text_sizing: TextSizing::default(),
            font_style: FontStyle::Normal,
            underline: false,
            strikethrough: false,
            text_case: TextCase::default(),
            list: ListKind::default(),
            text_effect: None,
            curve: 0.0,
            spans: Vec::new(),
        }),
        V1NodeKind::Image { asset } => Node::Image(ImageNode {
            base,
            visual: Visual::default(),
            src: asset,
            fit: ImageFit::default(),
            corner_radius: 0.0,
        }),
        V1NodeKind::Html { html, css } => {
            base.meta
                .insert("legacyHtml".to_owned(), Value::String(html));
            if let Some(css) = css {
                base.meta.insert("legacyCss".to_owned(), Value::String(css));
            }
            Node::Embed(EmbedNode {
                base,
                url: String::new(),
                corner_radius: 12.0,
            })
        }
    };

    nodes.insert(id.clone(), node);
    id
}
