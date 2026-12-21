use std::fmt::Write as _;

use archa_core::Id;
use archa_models::{DocumentSource, DocumentSummary, Node};

use super::Workspace;
use crate::dto::{DocumentState, FrameInfo, PageState};

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

pub(super) fn build(w: &Workspace, id: &Id) -> Option<DocumentState> {
    let session = w.find(id)?;
    let doc = &session.doc;
    let pages = doc
        .pages
        .iter()
        .map(|p| {
            let frames = doc
                .node(&p.root_id)
                .map(Node::children)
                .unwrap_or_default()
                .iter()
                .filter_map(|c| doc.node(c))
                .filter(|n| matches!(n, Node::Frame(_)))
                .map(|n| {
                    let b = n.base();
                    FrameInfo {
                        id: b.id.clone(),
                        name: b.name.clone(),
                        x: b.x,
                        y: b.y,
                        width: b.width,
                        height: b.height,
                        nodes: count(doc.subtree_size(&b.id).saturating_sub(1)),
                    }
                })
                .collect();
            PageState {
                id: p.id.clone(),
                name: p.name.clone(),
                root_id: p.root_id.clone(),
                frames,
            }
        })
        .collect();
    Some(DocumentState {
        document: session.summary(),
        active: w.active.as_ref() == Some(id),
        pages,
        nodes: count(doc.nodes.len()),
        variables: count(doc.variables.len()),
        comments: count(doc.comments.len()),
        report: session.report.clone(),
        others: w
            .open
            .iter()
            .filter(|s| s.doc.id() != id)
            .map(super::session::Session::summary)
            .collect(),
    })
}

fn size(n: f64) -> String {
    if (n - n.round()).abs() < 1e-9 {
        format!("{n:.0}")
    } else {
        format!("{n:.1}")
    }
}

impl DocumentState {
    /// The text the MCP `get_state` tool answers with.
    #[must_use]
    pub fn to_text(&self) -> String {
        let d = &self.document;
        let mut out = format!(
            "Document \"{}\" ({}){}\n",
            d.name,
            d.id,
            if self.active { " · active" } else { "" }
        );
        match (d.source, &d.path) {
            (DocumentSource::Legacy, Some(p)) => {
                let _ = writeln!(
                    out,
                    "  from {p} (read-only original; save_document copies it into the ArchaDev store){}",
                    if d.dirty { " · unsaved changes" } else { "" }
                );
            }
            (DocumentSource::Store, Some(p)) => {
                let _ = writeln!(out, "  stored in ArchaDev; imported from {p}");
            }
            _ => out.push_str("  stored in ArchaDev\n"),
        }
        let _ = writeln!(
            out,
            "{} pages, {} nodes, {} variables, {} comments",
            self.pages.len(),
            self.nodes,
            self.variables,
            self.comments
        );
        for p in &self.pages {
            let _ = writeln!(
                out,
                "Page \"{}\" (root \"{}\"), {} top-level frames:",
                p.name,
                p.root_id,
                p.frames.len()
            );
            for f in &p.frames {
                let _ = writeln!(
                    out,
                    "  {} \"{}\" {}×{} at ({}, {}) · {} nodes",
                    f.name,
                    f.id,
                    size(f.width),
                    size(f.height),
                    size(f.x),
                    size(f.y),
                    f.nodes
                );
            }
        }
        if let Some(r) = &self.report {
            if r.migrated {
                let _ = writeln!(
                    out,
                    "File format {} was migrated in memory.",
                    r.file_version
                );
            }
            if !r.unknown_fields.is_empty() {
                let shown: Vec<&str> = r
                    .unknown_fields
                    .iter()
                    .take(5)
                    .map(String::as_str)
                    .collect();
                let _ = writeln!(
                    out,
                    "{} fields in the file are unknown to this version and were not loaded, e.g. {}",
                    r.unknown_fields.len(),
                    shown.join(", ")
                );
            }
            for w in &r.warnings {
                let _ = writeln!(out, "Warning: {w}");
            }
        }
        if !self.others.is_empty() {
            out.push_str("Other open documents:\n");
            for o in &self.others {
                out.push_str(&line(o));
            }
        }
        out
    }
}

/// One line of `list_documents`.
pub(crate) fn line(d: &DocumentSummary) -> String {
    let place = match (&d.path, d.source) {
        (Some(p), _) => format!("file: {p}"),
        (None, _) => "stored in ArchaDev".to_owned(),
    };
    let flags = format!(
        "{}{}",
        if d.open { "" } else { " · not open" },
        if d.dirty { " · unsaved changes" } else { "" }
    );
    format!("{} ({}){flags}\n  {place}\n", d.name, d.id)
}
