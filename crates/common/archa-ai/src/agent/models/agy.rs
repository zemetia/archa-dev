//! Antigravity model list: `agy models` prints one `<id>\t<label>` line per model. Reasoning
//! effort is part of the id (`gemini-helium-high`), so variants of one family are folded into a
//! single model whose effort levels are the suffixes; the runner puts the suffix back.

use super::{AgentModel, Loaded, ModelGroup, cap_models, clean_text, is_effort, is_model_id};
use crate::agent::AdapterId;

const ORDER: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// Parses `agy models` stdout.
///
/// # Errors
/// When no line looks like `<id>\t<label>`.
pub fn parse_models(stdout: &str) -> Result<Loaded, String> {
    let mut families: Vec<(String, String, Vec<String>)> = Vec::new();
    for line in stdout.lines() {
        let Some((id, label)) = line.trim_end().split_once('\t') else {
            continue;
        };
        let id = id.trim();
        let Some(label) = clean_text(label, 80) else {
            continue;
        };
        let label = label.as_str();
        if !is_model_id(id) {
            continue;
        }
        let (base, level) = match id.rsplit_once('-') {
            Some((b, l)) if is_effort(l) => (b, Some(l)),
            _ => (id, None),
        };
        let base_label = match (level, label.rsplit_once(" (")) {
            (Some(_), Some((l, _))) => l.trim(),
            _ => label,
        };
        let idx = families
            .iter()
            .position(|f| f.0 == base)
            .unwrap_or_else(|| {
                families.push((base.to_owned(), base_label.to_owned(), Vec::new()));
                families.len() - 1
            });
        if let Some(l) = level
            && !families[idx].2.iter().any(|x| x == l)
        {
            families[idx].2.push(l.to_owned());
        }
    }
    if families.is_empty() {
        return Err("`agy models` listed no models".to_owned());
    }
    let mut models: Vec<AgentModel> = families
        .into_iter()
        .map(|(id, label, mut levels)| {
            levels.sort_by_key(|l| ORDER.iter().position(|o| o == l));
            let default_effort = if levels.iter().any(|l| l == "medium") {
                Some("medium".to_owned())
            } else {
                levels.first().cloned()
            };
            AgentModel {
                id,
                label,
                description: None,
                agent: AdapterId::Agy,
                group: ModelGroup::Main,
                min_cli_version: None,
                needs_update: false,
                effort_levels: levels,
                default_effort,
                fast_mode: false,
            }
        })
        .collect();
    cap_models(&mut models);
    Ok(Loaded {
        models,
        fetched_at_ms: None,
        stale_at_ms: None,
    })
}
