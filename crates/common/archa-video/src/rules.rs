//! Static rules for AI written scene code. The sandbox enforces the same things at run time; this catches mistakes
//! before the code is stored so the agent gets the error in the tool result.

use serde::Deserialize;
use std::sync::OnceLock;

const RULES_JSON: &str = include_str!("../data/scene-rules.json");

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneRules {
    /// The function every scene must define.
    pub entry: String,
    pub forbidden: Vec<String>,
    pub max_code_bytes: usize,
}

pub fn rules() -> &'static SceneRules {
    static RULES: OnceLock<SceneRules> = OnceLock::new();
    RULES.get_or_init(|| serde_json::from_str(RULES_JSON).expect("scene-rules.json is valid"))
}
