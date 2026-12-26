use std::cell::Cell;
use std::time::Duration;

use super::*;

const AGY_OUT: &str = "gemini-helium-high\tGemini Helium (High)\n\
gemini-helium-xhigh\tGemini Helium (XHigh)\n\
gemini-helium-medium\tGemini Helium (Medium)\n\
gemini-helium-low\tGemini Helium (Low)\n\
gemini-4-hydrogen-high\tGemini Hydrogen (High)\n\
gemini-4-hydrogen-low\tGemini Hydrogen (Low)\n\
plain-model\tPlain Model\n\
junk line without tab\n";

const CLAUDE_JSON: &str = r#"{"version":2,"fetchedAt":1796199835313,"catalog":{"config":{"models":[
 {"id":"claude-opus-5-5","name":"Opus 5.5","description":"Complex","section":"main",
  "fast_mode":{"type":"toggle"},"min_claude_code_version":"2.1.280",
  "runtime":{"effort_levels":["low","medium","high","xhigh","max","bogus"],"default_effort":"medium"}},
 {"id":"claude-fable-5-2","name":"Fable 5.2","section":"main","min_claude_code_version":"2.1.354",
  "runtime":{"effort_levels":["low","medium"],"default_effort":"nope"}},
 {"id":"claude-haiku-4-5-20251001","name":"Haiku 4.5","section":"overflow","runtime":{}},
 {"id":"claude-opus-5-5","name":"dup","runtime":{}},
 {"id":"claude-old","name":"Old","section":"deprecated","runtime":{}},
 {"id":"claude-off","name":"Off","disabled":true,"runtime":{}},
 {"id":"--bad","name":"bad","runtime":{}},
 {"name":"no id"}
]}}}"#;

#[test]
fn versions_parse_and_compare() {
    assert_eq!(
        parse_version("2.1.337 (Claude Code)"),
        Some(vec![2, 1, 337])
    );
    assert_eq!(version_text("codex-cli 0.9.1"), Some("0.9.1".to_owned()));
    assert_eq!(parse_version("nothing"), None);
    assert!(is_older("2.1.337", "2.1.354"));
    assert!(!is_older("2.1.354", "2.1.354"));
    assert!(!is_older("2.2", "2.1.354"));
    assert!(is_older("2.1", "2.1.1"));
    assert!(!is_older("garbage", "2.1.1"));
    assert!(is_older("2.1.9", "2.1.10"), "numeric, not lexical");
}

#[test]
fn claude_catalog_parses_levels_groups_and_min_version() {
    let l = claude::parse_catalog(CLAUDE_JSON).unwrap();
    assert_eq!(l.fetched_at_ms, Some(1_796_199_835_313));
    let ids: Vec<_> = l.models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "claude-opus-5-5",
            "claude-fable-5-2",
            "claude-haiku-4-5-20251001"
        ]
    );
    let opus = &l.models[0];
    assert_eq!(
        opus.effort_levels,
        ["low", "medium", "high", "xhigh", "max"]
    );
    assert_eq!(opus.default_effort.as_deref(), Some("medium"));
    assert!(opus.fast_mode);
    assert_eq!(opus.group, ModelGroup::Main);
    assert_eq!(opus.min_cli_version.as_deref(), Some("2.1.280"));
    // A default that is not one of the levels falls back to the first level.
    assert_eq!(l.models[1].default_effort.as_deref(), Some("low"));
    // No effort support: no levels, no default.
    assert_eq!(l.models[2].effort_levels, Vec::<String>::new());
    assert_eq!(l.models[2].default_effort, None);
    assert_eq!(l.models[2].group, ModelGroup::More);
    assert!(claude::parse_catalog("{}").is_err());
    assert!(claude::parse_catalog("not json").is_err());
}

#[test]
fn claude_load_takes_newest_catalog_and_ignores_floor_file() {
    let dir = tempfile::tempdir().unwrap();
    let old = CLAUDE_JSON
        .replace("1796199835313", "1000")
        .replace("Opus 5.5", "Old");
    std::fs::write(dir.path().join("a-cc.json"), old).unwrap();
    std::fs::write(dir.path().join("b-ccd.json"), CLAUDE_JSON).unwrap();
    std::fs::write(dir.path().join("published-floor.json"), "{}").unwrap();
    std::fs::write(dir.path().join("broken.json"), "{").unwrap();
    // The trimmed sidecar carries the same fetch time but no names or effort levels: never pick it.
    let badges = r#"{"version":2,"fetchedAt":1796199835313,"catalog":{"config":{"models":[{"id":"claude-opus-5-5","section":"main"}]}}}"#;
    std::fs::write(dir.path().join("b-ccd.badges.json"), badges).unwrap();
    let l = claude::load(dir.path()).unwrap();
    assert_eq!(l.models[0].label, "Opus 5.5");
    assert!(claude::source_stamp(dir.path()).is_some());
    let empty = tempfile::tempdir().unwrap();
    assert!(claude::load(empty.path()).is_err());
}

#[test]
fn agy_models_fold_effort_variants_into_one_model() {
    let l = agy::parse_models(AGY_OUT).unwrap();
    let ids: Vec<_> = l.models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["gemini-helium", "gemini-4-hydrogen", "plain-model"]);
    assert_eq!(l.models[0].label, "Gemini Helium");
    assert_eq!(
        l.models[0].effort_levels,
        ["low", "medium", "high", "xhigh"]
    );
    assert_eq!(l.models[0].default_effort.as_deref(), Some("medium"));
    assert_eq!(l.models[1].effort_levels, ["low", "high"]);
    assert_eq!(l.models[1].default_effort.as_deref(), Some("low"));
    assert_eq!(l.models[2].effort_levels, Vec::<String>::new());
    assert!(agy::parse_models("Fetching available models...\n").is_err());
}

fn catalog(id: AdapterId, loaded: Loaded, version: &str) -> ModelCatalog {
    build_catalog(id, Some(version), Ok(loaded))
}

#[test]
fn build_marks_models_that_need_a_newer_cli() {
    let l = claude::parse_catalog(CLAUDE_JSON).unwrap();
    let c = catalog(AdapterId::Claude, l, "2.1.337");
    assert_eq!(c.source, CatalogSource::Cli);
    assert!(!c.models[0].needs_update);
    assert!(c.models[1].needs_update, "needs 2.1.354");
    assert_eq!(c.update_command.as_deref(), Some("claude update"));
    assert_eq!(c.cli_version.as_deref(), Some("2.1.337"));
}

#[test]
fn failed_read_gives_marked_fallback() {
    let c = build_catalog(AdapterId::Agy, Some("1.6.4"), Err("timed out".to_owned()));
    assert_eq!(c.source, CatalogSource::Fallback);
    assert_ne!(c.models.len(), 0);
    assert!(c.note.as_deref().unwrap().contains("timed out"));
    let n = not_installed(AdapterId::Claude);
    assert!(!n.installed);
    assert_eq!(n.models.len(), 0);
}

#[test]
fn fallback_tables_are_well_formed() {
    for id in AdapterId::ALL {
        for m in fallback_models(id) {
            assert!(is_model_id(&m.id), "{}", m.id);
            assert!(m.effort_levels.iter().all(|l| is_effort(l)));
            if let Some(d) = &m.default_effort {
                assert!(m.effort_levels.contains(d));
            }
        }
    }
}

#[test]
fn cache_reuses_until_key_ttl_or_refresh() {
    let cache: CatalogCache<AdapterId, u32> = CatalogCache::new();
    let calls = Cell::new(0);
    let id = AdapterId::Claude;
    let counter = &calls;
    let load = |ttl: Duration| {
        move |_| {
            counter.set(counter.get() + 1);
            (not_installed(AdapterId::Claude), ttl)
        }
    };
    let long = Duration::from_secs(60);
    cache.get_or_load(id, &1, false, load(long));
    cache.get_or_load(id, &1, false, load(long));
    assert_eq!(calls.get(), 1, "second call is cached");
    cache.get_or_load(id, &2, false, load(long));
    assert_eq!(
        calls.get(),
        2,
        "a changed key (binary or catalog mtime) reloads"
    );
    cache.get_or_load(id, &2, true, load(long));
    assert_eq!(calls.get(), 3, "refresh reloads");
    cache.get_or_load(id, &2, false, load(Duration::ZERO));
    assert_eq!(calls.get(), 3, "still the 60s entry");
    cache.get_or_load(id, &3, false, load(Duration::ZERO));
    cache.get_or_load(id, &3, false, load(long));
    assert_eq!(calls.get(), 5, "a zero TTL expires at once");
}

fn claude_catalog() -> ModelCatalog {
    catalog(
        AdapterId::Claude,
        claude::parse_catalog(CLAUDE_JSON).unwrap(),
        "2.1.337",
    )
}

#[test]
fn selection_accepts_listed_model_and_effort() {
    let c = claude_catalog();
    let s = resolve_selection(&c, Some("claude-opus-5-5"), Some("xhigh"), true).unwrap();
    assert_eq!(s.model.as_deref(), Some("claude-opus-5-5"));
    assert_eq!(s.effort.as_deref(), Some("xhigh"));
    assert!(s.fast_mode);
    let d = resolve_selection(&c, None, None, true).unwrap();
    assert_eq!(d, ResolvedSelection::default(), "fast mode needs a model");
}

#[test]
fn selection_refuses_bad_input() {
    let c = claude_catalog();
    let err = |m, e, f| resolve_selection(&c, m, e, f).unwrap_err().to_string();
    assert!(err(Some("nope"), None, false).contains("does not offer"));
    assert!(err(Some("--evil"), None, false).contains("invalid model"));
    assert!(err(Some("a b"), None, false).contains("invalid model"));
    assert!(err(Some("claude-opus-5-5"), Some("ultra"), false).contains("invalid effort"));
    assert!(
        err(Some("claude-fable-5-2"), Some("max"), false).contains("2.1.354"),
        "too old"
    );
    assert!(err(Some("claude-haiku-4-5-20251001"), Some("low"), false).contains("effort"));
    assert!(err(Some("claude-haiku-4-5-20251001"), None, true).contains("fast"));
    assert!(err(None, Some("--x"), false).contains("invalid effort"));
}

#[test]
fn selection_folds_agy_effort_into_the_model_id() {
    let c = catalog(AdapterId::Agy, agy::parse_models(AGY_OUT).unwrap(), "1.6.4");
    let s = resolve_selection(&c, Some("gemini-helium"), Some("xhigh"), false).unwrap();
    assert_eq!(s.model.as_deref(), Some("gemini-helium-xhigh"));
    assert_eq!(s.effort, None);
    let d = resolve_selection(&c, Some("gemini-helium"), None, false).unwrap();
    assert_eq!(d.model.as_deref(), Some("gemini-helium-medium"));
    let p = resolve_selection(&c, Some("plain-model"), None, false).unwrap();
    assert_eq!(p.model.as_deref(), Some("plain-model"));
    assert!(resolve_selection(&c, Some("gemini-4-hydrogen"), Some("medium"), false).is_err());
}

#[test]
fn fallback_catalog_lets_a_well_formed_unknown_model_through() {
    let c = build_catalog(AdapterId::Claude, None, Err("no catalog".to_owned()));
    let s = resolve_selection(&c, Some("claude-future-9"), Some("high"), true).unwrap();
    assert_eq!(s.model.as_deref(), Some("claude-future-9"));
    assert!(
        !s.fast_mode,
        "fast mode is never assumed for an unknown model"
    );
    assert!(resolve_selection(&c, Some("-x"), None, false).is_err());
}
