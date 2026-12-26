//! Built-in model lists, used only when a CLI cannot be asked (not installed, no catalog, it
//! failed). The result is always marked `source: fallback`. Update the tables here when models
//! change; nothing else hard-codes a model id.

use super::{AgentModel, ModelGroup};
use crate::agent::AdapterId;

const FULL: &[&str] = &["low", "medium", "high", "xhigh", "max"];
const LEGACY: &[&str] = &["low", "medium", "high", "max"];
const FOUR: &[&str] = &["low", "medium", "high", "xhigh"];
const THREE: &[&str] = &["low", "medium", "high"];

/// One row of a table: id, label, description, group, effort levels, default effort, fast mode,
/// minimum CLI version.
struct Row(
    &'static str,
    &'static str,
    &'static str,
    ModelGroup,
    &'static [&'static str],
    &'static str,
    bool,
    Option<&'static str>,
);

const MAIN: ModelGroup = ModelGroup::Main;
const MORE: ModelGroup = ModelGroup::More;

const CLAUDE: &[Row] = &[
    Row(
        "claude-opus-5-5",
        "Opus 5.5",
        "Complex work and everyday tasks",
        MAIN,
        FULL,
        "medium",
        true,
        Some("2.1.280"),
    ),
    Row(
        "claude-sonnet-5-5",
        "Sonnet 5.5",
        "Efficient for simpler tasks",
        MAIN,
        FULL,
        "medium",
        false,
        None,
    ),
    Row(
        "claude-haiku-5-5",
        "Haiku 5.5",
        "Quick edits, low latency",
        MAIN,
        FULL,
        "medium",
        false,
        None,
    ),
    Row(
        "claude-fable-5-2",
        "Fable 5.2",
        "Toughest challenges",
        MAIN,
        FULL,
        "medium",
        true,
        Some("2.1.290"),
    ),
    Row(
        "claude-sonnet-4-6",
        "Sonnet 4.6",
        "Previous generation",
        MORE,
        LEGACY,
        "high",
        false,
        None,
    ),
    Row(
        "claude-opus-4-6",
        "Opus 4.6",
        "Previous generation",
        MORE,
        LEGACY,
        "high",
        true,
        None,
    ),
];

const AGY: &[Row] = &[
    Row(
        "gemini-helium",
        "Gemini Helium",
        "Antigravity",
        MAIN,
        FOUR,
        "medium",
        false,
        None,
    ),
    Row(
        "gemini-4-hydrogen",
        "Gemini Hydrogen",
        "Antigravity",
        MAIN,
        FOUR,
        "medium",
        false,
        None,
    ),
];

// Unverified: no Codex CLI was available to list its models.
const CODEX: &[Row] = &[
    Row(
        "gpt-5",
        "GPT-5",
        "High reasoning",
        MAIN,
        THREE,
        "medium",
        false,
        None,
    ),
    Row(
        "o4-mini",
        "o4-mini",
        "Fast, low cost",
        MAIN,
        THREE,
        "medium",
        false,
        None,
    ),
];

/// Fallback models for `id` (snapshot of what each CLI listed in December 2026).
#[must_use]
pub fn fallback_models(id: AdapterId) -> Vec<AgentModel> {
    let rows = match id {
        AdapterId::Claude => CLAUDE,
        AdapterId::Agy => AGY,
        AdapterId::Codex => CODEX,
    };
    rows.iter()
        .map(
            |Row(mid, label, desc, group, levels, default, fast, min)| AgentModel {
                id: (*mid).to_owned(),
                label: (*label).to_owned(),
                description: Some((*desc).to_owned()),
                agent: id,
                group: *group,
                min_cli_version: min.map(str::to_owned),
                needs_update: false,
                effort_levels: levels.iter().map(|s| (*s).to_owned()).collect(),
                default_effort: (!levels.is_empty()).then(|| (*default).to_owned()),
                fast_mode: *fast,
            },
        )
        .collect()
}
