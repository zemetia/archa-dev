//! Reads a `.archa` file of the Electron app (a zip: `manifest.json`, `document.json`, `pages/<id>.json`).
//! Read-only: nothing here writes next to, or into, the original.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use archa_models::{
    Comment, Document, DocumentMeta, FORMAT_VERSION, ImportReport, Node, PageRef, Variable,
    dropped_paths,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Result, StorageError};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format: String,
    format_version: u32,
    id: archa_core::Id,
    name: String,
    created_with: String,
    pages: Vec<ManifestPage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestPage {
    id: archa_core::Id,
    name: String,
    root_id: archa_core::Id,
    entry: String,
}

#[derive(Deserialize)]
struct PageFile {
    nodes: BTreeMap<String, Value>,
}

fn bad(msg: impl std::fmt::Display) -> StorageError {
    StorageError::LegacyFormat(msg.to_string())
}

fn read_json(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<Value> {
    let mut file = zip
        .by_name(name)
        .map_err(|_| bad(format!("missing {name}")))?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)
        .map_err(|e| bad(format!("{name}: {e}")))?;
    serde_json::from_slice(&buf).map_err(|e| bad(format!("{name} is not valid JSON: {e}")))
}

/// Header of a `.archa` file: enough for a list row without decoding every page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peek {
    pub id: archa_core::Id,
    pub name: String,
    pub format_version: u32,
    pub pages: usize,
}

/// Reads only `manifest.json`.
pub fn peek(bytes: &[u8]) -> Result<Peek> {
    let mut zip =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| bad("zip could not be read"))?;
    let raw = read_json(&mut zip, "manifest.json")?;
    let m: Manifest =
        serde_json::from_value(raw).map_err(|e| bad(format!("invalid manifest.json: {e}")))?;
    Ok(Peek {
        id: m.id,
        name: m.name,
        format_version: m.format_version,
        pages: m.pages.len(),
    })
}

/// Decodes `.archa` bytes into a [`Document`] (the same checks and migrations as the old `decodeArcha`).
pub fn decode(bytes: &[u8]) -> Result<(Document, ImportReport)> {
    let mut zip =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| bad("zip could not be read"))?;
    let manifest_raw = read_json(&mut zip, "manifest.json")?;
    let manifest: Manifest = serde_json::from_value(manifest_raw)
        .map_err(|e| bad(format!("invalid manifest.json: {e}")))?;
    if manifest.format != "archa" {
        return Err(bad(format!(
            "manifest format is {:?}, expected \"archa\"",
            manifest.format
        )));
    }
    if manifest.format_version > FORMAT_VERSION {
        return Err(StorageError::FutureVersion {
            found: manifest.format_version,
            supported: FORMAT_VERSION,
        });
    }
    if manifest.format_version == 0 {
        return Err(bad("formatVersion 0"));
    }
    let document_raw = read_json(&mut zip, "document.json")?;
    let mut report = ImportReport {
        file_version: manifest.format_version,
        migrated: manifest.format_version < FORMAT_VERSION,
        ..ImportReport::default()
    };

    // Migrations 1->5: v1 files lack `variables` / `comments` (serde defaults add them); v2..v5 only added values,
    // and `asset:` / `data:` sources are resolved lazily by the reader (nothing is written out).
    let mut nodes = BTreeMap::new();
    for page in &manifest.pages {
        let raw = read_json(&mut zip, &page.entry)?;
        let file: PageFile =
            serde_json::from_value(raw).map_err(|e| bad(format!("{}: {e}", page.entry)))?;
        for (id, raw_node) in file.nodes {
            let node: Node = serde_json::from_value(raw_node.clone())
                .map_err(|e| bad(format!("node {id} in {} is invalid: {e}", page.entry)))?;
            let kept = serde_json::to_value(&node).map_err(|e| bad(e.to_string()))?;
            for path in dropped_paths(&raw_node, &kept) {
                report.unknown_fields.push(format!("nodes.{id}.{path}"));
            }
            nodes.insert(archa_core::Id::parse(&id)?, node);
        }
    }

    let variables = list::<Variable>(&document_raw, "variables", &mut report)?;
    let comments = list::<Comment>(&document_raw, "comments", &mut report)?;

    let doc = Document {
        meta: DocumentMeta {
            id: manifest.id,
            name: manifest.name,
            format_version: FORMAT_VERSION,
            created_with: manifest.created_with,
        },
        pages: manifest
            .pages
            .into_iter()
            .map(|p| PageRef {
                id: p.id,
                name: p.name,
                root_id: p.root_id,
            })
            .collect(),
        nodes,
        variables,
        comments,
    };
    report.warnings = doc.problems().iter().map(ToString::to_string).collect();
    Ok((doc, report))
}

/// Reads `document.json[key]` as a list, reporting dropped keys per element.
fn list<T>(document: &Value, key: &str, report: &mut ImportReport) -> Result<Vec<T>>
where
    T: serde::de::DeserializeOwned + Serialize,
{
    let Some(Value::Array(items)) = document.get(key) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(items.len());
    for (i, raw) in items.iter().enumerate() {
        let item: T = serde_json::from_value(raw.clone())
            .map_err(|e| bad(format!("document.json {key}[{i}] is invalid: {e}")))?;
        let kept = serde_json::to_value(&item).map_err(|e| bad(e.to_string()))?;
        for path in dropped_paths(raw, &kept) {
            report.unknown_fields.push(format!("{key}[{i}].{path}"));
        }
        out.push(item);
    }
    Ok(out)
}
