//! Claude Code model catalog.
//!
//! Claude Code has no command that lists models. It does keep its own catalog on disk
//! (`<config dir>/cache/model-catalog/*.json`, refreshed by the CLI from Anthropic), with each
//! model's effort levels, default effort, fast-mode support and `min_claude_code_version`. This
//! reads that file; the format is internal to Claude Code, so parsing is tolerant and any
//! failure falls back to the built-in list.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;

use super::{AgentModel, Loaded, ModelGroup, is_effort};
use crate::agent::AdapterId;

/// Directory holding Claude Code's catalog files.
#[must_use]
pub fn catalog_dir(home: Option<&Path>) -> Option<PathBuf> {
    let base = std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.map(|h| h.join(".claude")))?;
    Some(base.join("cache").join("model-catalog"))
}

fn candidate_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    rd.filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                // `*.badges.json` is a trimmed sidecar (ids and sections only); the floor file has no models.
                Path::new(n).extension().is_some_and(|e| e == "json")
                    && !n.ends_with(".badges.json")
                    && n != "published-floor.json"
            })
        })
        .collect()
}

/// Newest modification time among the catalog files: part of the cache key.
#[must_use]
pub fn source_stamp(dir: &Path) -> Option<SystemTime> {
    candidate_files(dir)
        .iter()
        .filter_map(|p| p.metadata().and_then(|m| m.modified()).ok())
        .max()
}

/// Reads the most recently fetched catalog in `dir`.
///
/// # Errors
/// When no readable catalog with models exists.
pub fn load(dir: &Path) -> Result<Loaded, String> {
    let mut best: Option<Loaded> = None;
    for path in candidate_files(dir) {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(parsed) = parse_catalog(&text) else {
            continue;
        };
        if best
            .as_ref()
            .is_none_or(|b| parsed.fetched_at_ms > b.fetched_at_ms)
        {
            best = Some(parsed);
        }
    }
    best.ok_or_else(|| format!("no Claude Code model catalog in {}", dir.display()))
}

/// Parses one catalog file.
///
/// # Errors
/// When the JSON has no `catalog.config.models` array or it yields no usable model.
pub fn parse_catalog(text: &str) -> Result<Loaded, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("catalog is not JSON: {e}"))?;
    let models = v
        .pointer("/catalog/config/models")
        .and_then(Value::as_array)
        .ok_or("catalog has no models")?;
    let mut out: Vec<AgentModel> = Vec::new();
    for m in models {
        let Some(id) = m.get("id").and_then(Value::as_str) else {
            continue;
        };
        let retired = m.get("disabled").and_then(Value::as_bool) == Some(true)
            || m.get("section").and_then(Value::as_str) == Some("deprecated");
        if retired || out.iter().any(|x| x.id == id) || !super::is_model_id(id) {
            continue;
        }
        let runtime = m.get("runtime").unwrap_or(&Value::Null);
        let effort_levels: Vec<String> = runtime
            .get("effort_levels")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .filter(|l| is_effort(l))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let default_effort = runtime
            .get("default_effort")
            .and_then(Value::as_str)
            .filter(|d| effort_levels.iter().any(|l| l == d))
            .map(str::to_owned)
            .or_else(|| effort_levels.first().cloned());
        out.push(AgentModel {
            id: id.to_owned(),
            label: m
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(id)
                .to_owned(),
            description: m
                .get("description")
                .and_then(Value::as_str)
                .map(str::to_owned),
            agent: AdapterId::Claude,
            group: if m.get("section").and_then(Value::as_str) == Some("main") {
                ModelGroup::Main
            } else {
                ModelGroup::More
            },
            min_cli_version: m
                .get("min_claude_code_version")
                .and_then(Value::as_str)
                .map(str::to_owned),
            needs_update: false,
            default_effort: if effort_levels.is_empty() {
                None
            } else {
                default_effort
            },
            effort_levels,
            fast_mode: m
                .pointer("/fast_mode/type")
                .and_then(Value::as_str)
                .is_some_and(|t| t == "toggle"),
        });
    }
    if out.is_empty() {
        return Err("catalog lists no models".to_owned());
    }
    Ok(Loaded {
        models: out,
        fetched_at_ms: v.get("fetchedAt").and_then(Value::as_u64),
    })
}
