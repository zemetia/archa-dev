//! The document / workspace tools every MCP client sees, with the same names as the Electron app's MCP server:
//! `list_documents`, `open_document`, `new_document` (global) and `get_state`, `save_document` (document-bound).
//! `undo` and `redo` are additive v2 tools documented in `docs/knowledge/mcp-tools-stage3.md`.
//! They need the workspace, so they live here and not in `archa-tools`.

use std::fmt::Write as _;

use archa_tools::{ToolInfo, ToolScope, doc_property};
use serde_json::{Value, json};

use super::state::line;
use crate::{Api, ApiError, Result};

fn info(
    name: &'static str,
    description: &'static str,
    input_schema: Value,
    scope: ToolScope,
) -> ToolInfo {
    ToolInfo {
        name,
        description,
        input_schema,
        scope,
    }
}

pub(crate) fn list(bg_remove_installed: bool) -> Vec<ToolInfo> {
    let mut tools = vec![
        info(
            "get_state",
            "Overview of an ArchaDev document: pages, top-level frames with ids and sizes, counts, import notes and the other open documents. Call first.",
            json!({ "type": "object", "properties": { "doc": doc_property() } }),
            ToolScope::Document,
        ),
        info(
            "list_documents",
            "Documents ArchaDev knows: open ones first, then stored ones and recently opened .archa files. Pass an id, path or name as `doc` to any tool.",
            json!({ "type": "object", "properties": {} }),
            ToolScope::Global,
        ),
        info(
            "open_document",
            "Open a .archa file or a stored document by id or name. Returns the document id to pass as `doc`.",
            json!({
                "type": "object",
                "properties": { "path": { "type": "string", "description": "Absolute path of the .archa file (or a document id / name)" } },
                "required": ["path"]
            }),
            ToolScope::Global,
        ),
        info(
            "new_document",
            "Create an empty document in the ArchaDev store. It becomes the active document.",
            json!({ "type": "object", "properties": { "name": { "type": "string", "maxLength": 200 } } }),
            ToolScope::Global,
        ),
        info(
            "save_document",
            "Save a document. A document backed by a .archa file is written back to it; with `path` (absolute) it is saved to that .archa file (extension added) and lives there from then on; a document without a file is saved in the ArchaDev store.",
            json!({
                "type": "object",
                "properties": {
                    "doc": doc_property(),
                    "path": { "type": "string", "description": "Absolute path of the .archa file to save to (Save As). Omit to save in place" }
                }
            }),
            ToolScope::Document,
        ),
        info(
            "undo",
            "Undo the last document mutation (from UI or MCP).",
            json!({ "type": "object", "properties": { "doc": doc_property() } }),
            ToolScope::Document,
        ),
        info(
            "redo",
            "Redo the last undone document mutation.",
            json!({ "type": "object", "properties": { "doc": doc_property() } }),
            ToolScope::Document,
        ),
    ];
    if bg_remove_installed {
        tools.push(info(
            "remove_background",
            "Remove the background of an image on this computer via the installed background-remover plugin (BiRefNet lite, MIT). Returns transparent RGBA PNG + separate mask PNG.",
            json!({
                "type": "object",
                "properties": {
                    "imagePath": { "type": "string", "description": "Absolute path to source image (PNG, JPEG, or WebP)" },
                    "imageBase64": { "type": "string", "description": "Base64-encoded source image (or data: URL)" },
                    "modelId": { "type": "string", "description": "Model id: birefnet-lite (default), birefnet-full, or modnet" },
                    "precision": { "type": "string", "enum": ["fp32", "fp16", "uint8"], "description": "Model weight precision variant" },
                    "provider": { "type": "string", "enum": ["cpu", "directml", "auto"], "description": "Execution provider (default: cpu; directml/auto try DirectML on Windows with CPU fallback)" },
                    "threshold": { "type": "number", "minimum": 0.0, "maximum": 1.0, "description": "Soft edge threshold (default: 0.5)" },
                    "feather": { "type": "number", "minimum": 0.0, "maximum": 64.0, "description": "Feather radius in pixels (default: 0)" },
                    "refineEdges": { "type": "boolean", "description": "Run full-resolution guided filter edge refinement (default: true)" },
                    "decontaminate": { "type": "boolean", "description": "Decontaminate foreground edge colors to reduce halo (default: true)" },
                    "outputPath": { "type": "string", "description": "Optional path to write the output transparent RGBA PNG" },
                    "maskOutputPath": { "type": "string", "description": "Optional path to write the separate grayscale mask PNG" }
                }
            }),
            ToolScope::Global,
        ));
    }
    tools
}

pub(crate) fn is_workspace_tool(name: &str) -> bool {
    matches!(
        name,
        "get_state"
            | "list_documents"
            | "open_document"
            | "new_document"
            | "save_document"
            | "undo"
            | "redo"
            | "remove_background"
    )
}

fn str_arg<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

impl Api {
    /// Runs one of the workspace tools; the answer is text, like the Electron app's tools.
    pub(crate) fn call_workspace_tool(
        &self,
        name: &str,
        input: &Value,
        doc: Option<&str>,
    ) -> Result<Value> {
        let text = match name {
            "list_documents" => {
                let docs = self.list_documents()?;
                if docs.is_empty() {
                    "No documents yet.".to_owned()
                } else {
                    docs.iter().map(line).collect::<String>()
                }
            }
            "open_document" => {
                let path = str_arg(input, "path")
                    .ok_or_else(|| ApiError::Unsupported("open_document needs `path`".into()))?;
                let opened = self.open_document(&path.replace('\\', "/"))?;
                let s = &opened.summary;
                let mut text = format!(
                    "Opened {} → doc \"{}\"",
                    s.path.as_deref().unwrap_or(&s.name),
                    s.id
                );
                if let Some(r) = &opened.report {
                    if !r.unknown_fields.is_empty() {
                        let _ = write!(
                            text,
                            "\nNote: {} unknown fields in the file were not loaded (get_state lists a few).",
                            r.unknown_fields.len()
                        );
                    }
                    for w in &r.warnings {
                        let _ = write!(text, "\nWarning: {w}");
                    }
                }
                text
            }
            "new_document" => {
                let name = str_arg(input, "name").unwrap_or("Untitled");
                let created = self.create_document(name)?;
                format!("New document \"{name}\" → doc \"{}\"", created.id())
            }
            "save_document" => {
                let saved = self.save_document(doc, str_arg(input, "path"))?;
                let place = saved
                    .path
                    .as_deref()
                    .map_or_else(|| "ArchaDev store".to_owned(), str::to_owned);
                format!("Saved \"{}\" → {place} (doc \"{}\")", saved.name, saved.id)
            }
            "undo" => {
                let id = self.resolve_document(doc)?;
                match self.undo_document(&id)? {
                    Some(res) => format!(
                        "Undid change on doc \"{}\" (rev {})",
                        res.doc_id, res.revision
                    ),
                    None => "Nothing to undo.".to_owned(),
                }
            }
            "redo" => {
                let id = self.resolve_document(doc)?;
                match self.redo_document(&id)? {
                    Some(res) => format!(
                        "Redid change on doc \"{}\" (rev {})",
                        res.doc_id, res.revision
                    ),
                    None => "Nothing to redo.".to_owned(),
                }
            }
            "get_state" => self.get_state(doc)?.to_text(),
            "remove_background" => {
                let req: crate::RemoveBackgroundRequest = serde_json::from_value(input.clone())?;
                let res = self.remove_background(&req)?;
                return Ok(serde_json::to_value(res)?);
            }
            other => return Err(archa_tools::ToolError::Unknown(other.to_owned()).into()),
        };
        Ok(Value::String(text))
    }
}
