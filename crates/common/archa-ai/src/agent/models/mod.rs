//! Model catalogs of the agent CLIs: what each installed CLI offers, with effort levels and the
//! minimum CLI version, cached with a TTL and invalidated when the CLI binary or its catalog
//! file changes. Also validates the model/effort the UI picked before they reach an argv.
//!
//! Sources (details in the PR that introduced this): Claude Code reads its own on-disk catalog
//! ([`claude`]), Antigravity runs `agy models` ([`agy`]), Codex has no verified source yet and
//! uses the fallback table ([`fallback`]).

mod agy;
mod cache;
mod claude;
mod fallback;
mod version;

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use super::AdapterId;
use super::adapter_probe::{FAIL_TTL, ProbeKey, probe_cached_with};
use super::bin_resolve::{ResolveEnv, probe_version, resolve_bin_in, run_capture};
use crate::error::{AiError, Result};

pub use cache::{CatalogCache, Lookup};
pub use fallback::fallback_models;
#[cfg(test)]
use version::parse_version;
pub use version::{is_older, version_text};

/// How long a catalog read from a CLI is trusted.
pub const CATALOG_TTL: Duration = Duration::from_secs(600);
/// How long a fallback result is kept before the CLI is asked again.
pub const FALLBACK_TTL: Duration = Duration::from_secs(60);
const LIST_TIMEOUT: Duration = Duration::from_secs(20);

/// Effort levels any CLI accepts, weakest first.
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

#[must_use]
pub fn is_effort(s: &str) -> bool {
    EFFORTS.contains(&s)
}

/// Model ids are put in argv: letters, digits and `. _ - : / [ ] @ +`, no leading dash.
#[must_use]
pub fn is_model_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.starts_with('-')
        && s.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'.' | b'_' | b'-' | b':' | b'/' | b'[' | b']' | b'@' | b'+'
                )
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelGroup {
    /// Shown first (the CLI's recommended models).
    Main,
    /// Older or less common models.
    More,
}

/// Where a catalog came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CatalogSource {
    /// Read from the installed CLI (its command or its own catalog file).
    Cli,
    /// Built-in table: the CLI could not be asked. May be out of date.
    Fallback,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentModel {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub agent: AdapterId,
    pub group: ModelGroup,
    /// Oldest CLI version that can use this model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_cli_version: Option<String>,
    /// The installed CLI is older than `min_cli_version`.
    pub needs_update: bool,
    /// Valid effort levels, weakest first; empty when the model has no effort setting.
    pub effort_levels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
    /// The model supports the CLI's fast mode (shown as a toggle).
    pub fast_mode: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalog {
    pub agent: AdapterId,
    pub installed: bool,
    pub source: CatalogSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli_version: Option<String>,
    pub models: Vec<AgentModel>,
    /// Command that updates the CLI (shown to the user, never run for them).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_command: Option<String>,
    /// When the CLI last refreshed its catalog (ms since epoch), if it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched_at_ms: Option<u64>,
    /// When the CLI itself considers the catalog out of date (ms since epoch), if it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale_at_ms: Option<u64>,
    /// `stale_at_ms` has passed: the CLI has not refreshed its catalog since (it does so when it runs).
    #[serde(default)]
    pub stale: bool,
    /// Why the fallback is in use, or other caveats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Raw result of reading a CLI's catalog.
pub struct Loaded {
    pub models: Vec<AgentModel>,
    pub fetched_at_ms: Option<u64>,
    pub stale_at_ms: Option<u64>,
}

/// Largest catalog file or config file read (the data is untrusted).
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;
const MAX_MODELS: usize = 200;

/// `s` without control characters, trimmed and cut to `max` characters; `None` when nothing is left.
#[must_use]
pub fn clean_text(s: &str, max: usize) -> Option<String> {
    let t: String = s.chars().filter(|c| !c.is_control()).collect();
    let t = t.trim();
    (!t.is_empty()).then(|| t.chars().take(max).collect())
}

/// A version string only if it is digits and dots (at most 32 characters).
#[must_use]
pub fn clean_version(s: &str) -> Option<String> {
    let t = s.trim();
    (t.len() <= 32
        && t.contains(|c: char| c.is_ascii_digit())
        && t.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
    .then(|| t.to_owned())
}

/// Keeps the first [`MAX_MODELS`] models.
pub(crate) fn cap_models(models: &mut Vec<AgentModel>) {
    models.truncate(MAX_MODELS);
}

fn update_command(id: AdapterId) -> Option<String> {
    match id {
        AdapterId::Claude | AdapterId::Agy => Some(format!("{} update", id.bin())),
        AdapterId::Codex => None,
    }
}

/// Catalog for an adapter whose CLI was not found.
#[must_use]
pub fn not_installed(id: AdapterId) -> ModelCatalog {
    ModelCatalog {
        agent: id,
        installed: false,
        source: CatalogSource::Fallback,
        cli_version: None,
        models: Vec::new(),
        update_command: None,
        fetched_at_ms: None,
        stale_at_ms: None,
        stale: false,
        note: Some(format!("{} CLI is not installed", id.label())),
    }
}

/// Builds the catalog from what was read, marking models the installed CLI is too old for.
/// `now_ms` (ms since epoch) decides `stale`. A failed read becomes the fallback table with the reason in `note`.
#[must_use]
pub fn build_catalog(
    id: AdapterId,
    cli_version: Option<&str>,
    loaded: std::result::Result<Loaded, String>,
    now_ms: u64,
) -> ModelCatalog {
    let (source, mut models, fetched_at_ms, stale_at_ms, note) = match loaded {
        Ok(l) => (
            CatalogSource::Cli,
            l.models,
            l.fetched_at_ms,
            l.stale_at_ms,
            None,
        ),
        Err(e) => (
            CatalogSource::Fallback,
            fallback_models(id),
            None,
            None,
            Some(format!("Using the built-in model list: {e}")),
        ),
    };
    if let Some(v) = cli_version {
        for m in &mut models {
            m.needs_update = m
                .min_cli_version
                .as_deref()
                .is_some_and(|min| is_older(v, min));
        }
    }
    ModelCatalog {
        agent: id,
        installed: true,
        source,
        cli_version: cli_version.map(str::to_owned),
        models,
        update_command: update_command(id),
        fetched_at_ms,
        stale_at_ms,
        stale: stale_at_ms.is_some_and(|s| now_ms > s),
        note,
    }
}

/// Everything that decides whether a cached catalog is still the right one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogKey {
    bin: ProbeKey,
    source: Option<SystemTime>,
}

static CACHE: CatalogCache<AdapterId, CatalogKey> = CatalogCache::new();

#[derive(Clone)]
struct Source {
    bin: PathBuf,
    key: CatalogKey,
    claude: Option<claude::ClaudeSource>,
}

fn locate(id: AdapterId, env: &ResolveEnv) -> Option<Source> {
    let bin = resolve_bin_in(id.bin(), env)?;
    let claude = (id == AdapterId::Claude)
        .then(|| claude::locate(env.home.as_deref()))
        .flatten();
    let source = claude.as_ref().and_then(claude::source_stamp);
    Some(Source {
        key: CatalogKey {
            bin: ProbeKey::for_path(&bin),
            source,
        },
        bin,
        claude,
    })
}

fn load(id: AdapterId, src: &Source) -> std::result::Result<Loaded, String> {
    match id {
        AdapterId::Claude => {
            let c = src
                .claude
                .as_ref()
                .ok_or("cannot locate the Claude config directory")?;
            claude::load(c)
        }
        AdapterId::Agy => {
            let out = run_capture(&src.bin, &["models"], "`agy models`", LIST_TIMEOUT)?;
            agy::parse_models(&out.stdout)
        }
        AdapterId::Codex => Err("no verified way to list Codex models".to_owned()),
    }
}

fn load_catalog(id: AdapterId, src: &Source) -> (ModelCatalog, Duration) {
    let version = probe_cached_with(&src.key.bin, FAIL_TTL, || {
        probe_version(&src.bin, Duration::from_secs(8))
    })
    .ok()
    .and_then(|raw| version_text(&raw));
    let cat = build_catalog(id, version.as_deref(), load(id, src), now_ms());
    let ttl = if cat.source == CatalogSource::Cli {
        CATALOG_TTL
    } else {
        FALLBACK_TTL
    };
    (cat, ttl)
}

/// The model catalog of `id`. Cached (see [`CATALOG_TTL`]); `refresh` skips the cache. Can take
/// several seconds the first time (`agy models`): call off the UI path.
#[must_use]
pub fn model_catalog(id: AdapterId, refresh: bool) -> ModelCatalog {
    let env = ResolveEnv::from_process();
    let Some(src) = locate(id, &env) else {
        return not_installed(id);
    };
    CACHE.get_or_load(id, &src.key, refresh, |_| load_catalog(id, &src))
}

/// Like [`model_catalog`] for the path that starts an agent run: an expired cache entry is used as
/// it is and refreshed on a background thread, so a slow CLI never delays the run. Only with
/// nothing cached (or a changed CLI) does it load in the foreground.
#[must_use]
pub fn model_catalog_for_run(id: AdapterId) -> ModelCatalog {
    let env = ResolveEnv::from_process();
    let Some(src) = locate(id, &env) else {
        return not_installed(id);
    };
    match CACHE.lookup(id, &src.key) {
        Lookup::Fresh(c) => c,
        Lookup::Stale(c) => {
            std::thread::spawn(move || {
                CACHE.refresh_unless_running(id, &src.key, |_| load_catalog(id, &src));
            });
            c
        }
        Lookup::Miss => CACHE.get_or_load(id, &src.key, false, |_| load_catalog(id, &src)),
    }
}

/// A validated model choice, ready to turn into CLI arguments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResolvedSelection {
    /// Value for the CLI's `--model` (for Antigravity this already contains the effort suffix).
    pub model: Option<String>,
    /// Value for the CLI's effort flag; `None` when the CLI takes none or none was chosen.
    pub effort: Option<String>,
    pub fast_mode: bool,
}

/// Checks the model / effort / fast mode the UI sent against `catalog`.
///
/// A model the catalog does not list is refused, unless the catalog is only the fallback table
/// (then the list is known to be incomplete and a well-formed id is passed through).
///
/// # Errors
/// When the model is unknown, the CLI is too old for it, or the effort / fast mode is not
/// offered by that model.
pub fn resolve_selection(
    catalog: &ModelCatalog,
    model: Option<&str>,
    effort: Option<&str>,
    fast_mode: bool,
) -> Result<ResolvedSelection> {
    let bad = |m: String| AiError::Agent(m);
    if let Some(e) = effort
        && !is_effort(e)
    {
        return Err(bad(format!("invalid effort: {e}")));
    }
    let Some(model) = model else {
        return Ok(ResolvedSelection {
            model: None,
            effort: if catalog.agent == AdapterId::Agy {
                None
            } else {
                effort.map(str::to_owned)
            },
            fast_mode: false,
        });
    };
    if !is_model_id(model) {
        return Err(bad(format!("invalid model: {model}")));
    }
    let Some(m) = catalog.models.iter().find(|m| m.id == model) else {
        if catalog.source == CatalogSource::Fallback {
            return Ok(ResolvedSelection {
                model: Some(model.to_owned()),
                effort: effort.map(str::to_owned),
                fast_mode: false,
            });
        }
        return Err(bad(format!(
            "{} does not offer the model `{model}`",
            catalog.agent.label()
        )));
    };
    if m.needs_update {
        return Err(bad(format!(
            "{} needs {} or newer",
            m.label,
            m.min_cli_version.as_deref().unwrap_or("a newer CLI")
        )));
    }
    if let Some(e) = effort
        && !m.effort_levels.iter().any(|l| l == e)
    {
        return Err(bad(format!("{} does not support effort `{e}`", m.label)));
    }
    if fast_mode && !m.fast_mode {
        return Err(bad(format!("{} has no fast mode", m.label)));
    }
    let (model_arg, effort_arg) = if catalog.agent == AdapterId::Agy && !m.effort_levels.is_empty()
    {
        // Antigravity encodes effort in the model id; no effort chosen means the model default.
        let level = effort.or(m.default_effort.as_deref());
        (
            level.map_or_else(|| m.id.clone(), |l| format!("{}-{l}", m.id)),
            None,
        )
    } else {
        (m.id.clone(), effort.map(str::to_owned))
    };
    Ok(ResolvedSelection {
        model: Some(model_arg),
        effort: effort_arg,
        fast_mode,
    })
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests;
