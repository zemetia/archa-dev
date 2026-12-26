//! Claude Code model catalog.
//!
//! Claude Code has no command that lists models. It does keep its own catalog on disk
//! (`<config dir>/cache/model-catalog/*.json`, refreshed by the CLI from Anthropic whenever it runs),
//! with each model's effort levels, default effort, fast-mode support and `min_claude_code_version`.
//! This reads that file. The format is internal to Claude Code, so parsing is tolerant, the data is
//! treated as untrusted (size cap, cleaned text) and any failure falls back to the built-in list.
//!
//! The folder holds one file per organisation (`<org uuid>-<hash>-cc.json`, `-ccd.json`,
//! `tok-*.json`). The signed-in organisation is read from `<config dir>/.claude.json`
//! (`oauthAccount.organizationUuid`) and only its files are used. When it cannot be determined, only
//! models present in every file are offered.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;

use super::{
    AgentModel, Loaded, MAX_FILE_BYTES, ModelGroup, cap_models, clean_text, clean_version,
    is_effort,
};
use crate::agent::AdapterId;

/// Largest `.claude.json` read to find the signed-in organisation.
const MAX_CONFIG_BYTES: u64 = 16 * 1024 * 1024;

/// Where Claude Code keeps its catalog and who is signed in.
#[derive(Clone, Debug)]
pub struct ClaudeSource {
    pub catalog_dir: PathBuf,
    pub config_file: Option<PathBuf>,
    /// Signed-in organisation, when `.claude.json` says.
    pub org: Option<String>,
}

fn read_capped(path: &Path, max: u64) -> Option<String> {
    if path.metadata().ok()?.len() > max {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// Locates the catalog folder and the signed-in organisation.
#[must_use]
pub fn locate(home: Option<&Path>) -> Option<ClaudeSource> {
    let env_dir = std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let base = env_dir
        .clone()
        .or_else(|| home.map(|h| h.join(".claude")))?;
    let mut configs = Vec::new();
    match (&env_dir, home) {
        (Some(d), _) => configs.push(d.join(".claude.json")),
        (None, Some(h)) => {
            configs.push(h.join(".claude.json"));
            configs.push(h.join(".claude").join(".claude.json"));
        }
        (None, None) => {}
    }
    let config_file = configs.into_iter().find(|p| p.is_file());
    let org = config_file
        .as_deref()
        .and_then(|p| read_capped(p, MAX_CONFIG_BYTES))
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| {
            v.pointer("/oauthAccount/organizationUuid")
                .and_then(Value::as_str)
                .and_then(|s| clean_text(s, 64))
        });
    Some(ClaudeSource {
        catalog_dir: base.join("cache").join("model-catalog"),
        config_file,
        org,
    })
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

/// Newest modification time among the catalog files and the config file: part of the cache key
/// (a new fetch or an account switch changes it).
#[must_use]
pub fn source_stamp(src: &ClaudeSource) -> Option<SystemTime> {
    candidate_files(&src.catalog_dir)
        .iter()
        .chain(src.config_file.iter())
        .filter_map(|p| p.metadata().and_then(|m| m.modified()).ok())
        .max()
}

fn uuid_prefix(name: &str) -> Option<&str> {
    let p = name.get(..36)?;
    let ok = p.bytes().enumerate().all(|(i, b)| {
        if matches!(i, 8 | 13 | 18 | 23) {
            b == b'-'
        } else {
            b.is_ascii_hexdigit()
        }
    });
    ok.then_some(p)
}

/// Reads the catalog of the signed-in organisation (see the module docs).
///
/// # Errors
/// When no readable catalog applies.
pub fn load(src: &ClaudeSource) -> Result<Loaded, String> {
    let mut files: Vec<(Option<String>, Loaded)> = Vec::new();
    for path in candidate_files(&src.catalog_dir) {
        let Some(text) = read_capped(&path, MAX_FILE_BYTES) else {
            continue;
        };
        let Ok((loaded, org)) = parse_file(&text) else {
            continue;
        };
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        files.push((org.or_else(|| uuid_prefix(name).map(str::to_owned)), loaded));
    }
    choose(files, src.org.as_deref()).map_err(|e| format!("{e} (in {})", src.catalog_dir.display()))
}

/// Picks the catalog for `active_org`; with no known organisation, only models every file lists.
///
/// # Errors
/// When there is no file, or none for the signed-in organisation.
pub fn choose(
    mut files: Vec<(Option<String>, Loaded)>,
    active_org: Option<&str>,
) -> Result<Loaded, String> {
    if files.is_empty() {
        return Err("no Claude Code model catalog".to_owned());
    }
    let newest = |f: &(Option<String>, Loaded)| f.1.fetched_at_ms;
    if let Some(org) = active_org {
        files.retain(|f| f.0.as_deref() == Some(org));
        return files
            .into_iter()
            .max_by_key(|f| newest(f))
            .map(|f| f.1)
            .ok_or_else(|| "no catalog for the signed-in organisation yet".to_owned());
    }
    files.sort_by_key(|f| std::cmp::Reverse(newest(f)));
    let mut it = files.into_iter().map(|f| f.1);
    let mut base = it.next().ok_or("no Claude Code model catalog")?;
    let rest: Vec<Loaded> = it.collect();
    base.models
        .retain(|m| rest.iter().all(|l| l.models.iter().any(|o| o.id == m.id)));
    if base.models.is_empty() {
        return Err("the catalogs on disk share no model".to_owned());
    }
    Ok(base)
}

/// Parses one catalog file (organisation not needed). Used by tests; the loader uses [`parse_file`].
///
/// # Errors
/// When the JSON has no `catalog.config.models` array or it yields no usable model.
#[cfg(test)]
pub fn parse_catalog(text: &str) -> Result<Loaded, String> {
    parse_file(text).map(|(l, _)| l)
}

/// Parses one catalog file, also returning the organisation recorded in it, if any.
///
/// # Errors
/// As [`parse_catalog`].
pub fn parse_file(text: &str) -> Result<(Loaded, Option<String>), String> {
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
        let text_of = |k: &str, max: usize| {
            m.get(k)
                .and_then(Value::as_str)
                .and_then(|s| clean_text(s, max))
        };
        out.push(AgentModel {
            id: id.to_owned(),
            label: text_of("name", 80).unwrap_or_else(|| id.to_owned()),
            description: text_of("description", 200),
            agent: AdapterId::Claude,
            group: if m.get("section").and_then(Value::as_str) == Some("main") {
                ModelGroup::Main
            } else {
                ModelGroup::More
            },
            min_cli_version: m
                .get("min_claude_code_version")
                .and_then(Value::as_str)
                .and_then(clean_version),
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
    cap_models(&mut out);
    if out.is_empty() {
        return Err("catalog lists no models".to_owned());
    }
    let org = v
        .get("organizationUuid")
        .and_then(Value::as_str)
        .and_then(|s| clean_text(s, 64));
    Ok((
        Loaded {
            models: out,
            fetched_at_ms: v.get("fetchedAt").and_then(Value::as_u64),
            stale_at_ms: v.get("staleAt").and_then(Value::as_u64),
        },
        org,
    ))
}
