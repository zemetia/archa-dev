//! MCP / in-app agent tools for the asset library: `asset_list`, `asset_add`, `asset_download`.

use std::path::PathBuf;

use archa_assets::{AssetKind, Filter, Origin, Sort};
use archa_tools::{ToolError, ToolInfo, ToolScope};
use serde_json::{Value, json};

use crate::{Api, Result};

const LIST: &str = "asset_list";
const ADD: &str = "asset_add";
const DOWNLOAD: &str = "asset_download";

pub(crate) fn is_asset_tool(name: &str) -> bool {
    matches!(name, LIST | ADD | DOWNLOAD)
}

pub(crate) fn list() -> Vec<ToolInfo> {
    vec![
        ToolInfo {
            name: LIST,
            description: "List or search the asset library (<data dir>/assets): images, svg, video, audio, 3D models, textures, fonts, scenes, downloads and generated renders. Returns entries with a library `path` you can pass to video shot assets.",
            input_schema: json!({ "type": "object", "properties": {
                "folder": { "type": "string", "description": "Library folder such as images or generated/video; default the whole library" },
                "query": { "type": "string", "description": "Case-insensitive text to find in the path or source" },
                "kind": { "type": "string", "enum": ["image", "svg", "video", "audio", "model3d", "texture", "font", "scene", "other"] },
                "origin": { "type": "string", "enum": ["imported", "downloaded", "ai-generated", "exported"] },
                "sort": { "type": "string", "enum": ["name", "newest", "oldest", "largest", "smallest"] }
            } }),
            scope: ToolScope::Global,
        },
        ToolInfo {
            name: ADD,
            description: "Copy a file from this computer into the asset library (deduplicated by content). Returns the entry with its library `path`. Set origin to ai-generated for files you made.",
            input_schema: json!({ "type": "object", "properties": {
                "path": { "type": "string", "description": "Absolute path of the file on this computer" },
                "folder": { "type": "string", "description": "Library folder; default by file type" },
                "name": { "type": "string" },
                "origin": { "type": "string", "enum": ["imported", "ai-generated"] }
            }, "required": ["path"] }),
            scope: ToolScope::Global,
        },
        ToolInfo {
            name: DOWNLOAD,
            description: "Download a public http(s) file (up to 50 MB) into the asset library's downloads folder. Private/local addresses are refused.",
            input_schema: json!({ "type": "object", "properties": {
                "url": { "type": "string" },
                "folder": { "type": "string" },
                "name": { "type": "string" }
            }, "required": ["url"] }),
            scope: ToolScope::Global,
        },
    ]
}

fn bad(tool: &'static str, reason: &str) -> crate::ApiError {
    ToolError::BadInput {
        tool,
        reason: reason.to_owned(),
    }
    .into()
}

fn text<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn kind_of(name: &str) -> Option<AssetKind> {
    serde_json::from_value(json!(name)).ok()
}

fn origin_of(name: &str) -> Option<Origin> {
    serde_json::from_value(json!(name)).ok()
}

fn sort_of(name: Option<&str>) -> Sort {
    match name {
        Some("newest") => Sort::Newest,
        Some("oldest") => Sort::Oldest,
        Some("largest") => Sort::Largest,
        Some("smallest") => Sort::Smallest,
        _ => Sort::NameAsc,
    }
}

impl Api {
    pub(crate) fn call_asset_tool(&self, name: &str, input: &Value) -> Result<Value> {
        match name {
            LIST => {
                let mut filter = Filter::default();
                if let Some(k) = text(input, "kind") {
                    filter.kinds = vec![kind_of(k).ok_or_else(|| bad(LIST, "unknown `kind`"))?];
                }
                if let Some(o) = text(input, "origin") {
                    filter.origin =
                        Some(origin_of(o).ok_or_else(|| bad(LIST, "unknown `origin`"))?);
                }
                let sort = sort_of(text(input, "sort"));
                let entries = match text(input, "query") {
                    Some(q) => self.asset_search(q, &filter, sort),
                    None => {
                        self.asset_list(text(input, "folder").unwrap_or(""), true, &filter, sort)?
                    }
                };
                Ok(json!({ "count": entries.len(), "assets": entries }))
            }
            ADD => {
                let path = text(input, "path").ok_or_else(|| bad(ADD, "`path` is required"))?;
                let origin = match text(input, "origin") {
                    None | Some("imported") => Origin::Imported,
                    Some("ai-generated") => Origin::AiGenerated,
                    Some(_) => return Err(bad(ADD, "`origin` must be imported or ai-generated")),
                };
                let entry = self.asset_import(
                    &PathBuf::from(path),
                    text(input, "folder"),
                    text(input, "name"),
                    origin,
                )?;
                Ok(serde_json::to_value(entry)?)
            }
            DOWNLOAD => {
                let url = text(input, "url").ok_or_else(|| bad(DOWNLOAD, "`url` is required"))?;
                let entry = self.asset_download(url, text(input, "folder"), text(input, "name"))?;
                Ok(serde_json::to_value(entry)?)
            }
            other => Err(ToolError::Unknown(other.to_owned()).into()),
        }
    }
}
