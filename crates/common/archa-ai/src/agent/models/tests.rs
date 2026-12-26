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
    let src = |p: &std::path::Path, org: Option<&str>| claude::ClaudeSource {
        catalog_dir: p.to_path_buf(),
        config_file: None,
        org: org.map(str::to_owned),
    };
    let l = claude::load(&src(dir.path(), None)).unwrap();
    assert_eq!(l.models[0].label, "Opus 5.5");
    assert!(claude::source_stamp(&src(dir.path(), None)).is_some());
    let empty = tempfile::tempdir().unwrap();
    assert!(claude::load(&src(empty.path(), None)).is_err());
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
    build_catalog(id, Some(version), Ok(loaded), 0)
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
    let c = build_catalog(
        AdapterId::Agy,
        Some("1.6.4"),
        Err("timed out".to_owned()),
        0,
    );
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
    let c = build_catalog(AdapterId::Claude, None, Err("no catalog".to_owned()), 0);
    let s = resolve_selection(&c, Some("claude-future-9"), Some("high"), true).unwrap();
    assert_eq!(s.model.as_deref(), Some("claude-future-9"));
    assert!(
        !s.fast_mode,
        "fast mode is never assumed for an unknown model"
    );
    assert!(resolve_selection(&c, Some("-x"), None, false).is_err());
}

fn model(id: &str) -> AgentModel {
    fallback_models(AdapterId::Claude)
        .into_iter()
        .find(|m| m.id == id)
        .unwrap_or_else(|| AgentModel {
            id: id.to_owned(),
            label: id.to_owned(),
            ..fallback_models(AdapterId::Claude)[0].clone()
        })
}

fn loaded(ids: &[&str], fetched: u64) -> Loaded {
    Loaded {
        models: ids.iter().map(|i| model(i)).collect(),
        fetched_at_ms: Some(fetched),
        stale_at_ms: None,
    }
}

const ORG_A: &str = "11111111-1111-1111-1111-111111111111";
const ORG_B: &str = "22222222-2222-2222-2222-222222222222";

#[test]
fn claude_uses_only_the_signed_in_organisations_files() {
    let files = || {
        vec![
            (Some(ORG_A.to_owned()), loaded(&["claude-opus-5-5"], 100)),
            (Some(ORG_B.to_owned()), loaded(&["claude-sonnet-5-5"], 900)),
            (
                Some(ORG_A.to_owned()),
                loaded(&["claude-opus-5-5", "claude-haiku-5-5"], 500),
            ),
        ]
    };
    // Another organisation's newer file must not win.
    let l = claude::choose(files(), Some(ORG_A)).unwrap();
    assert_eq!(l.fetched_at_ms, Some(500));
    assert_eq!(l.models.len(), 2);
    // Signed in to an organisation that has no file: no guessing.
    assert!(claude::choose(files(), Some("33333333-3333-3333-3333-333333333333")).is_err());
    assert!(claude::choose(Vec::new(), None).is_err());
}

#[test]
fn claude_without_a_known_organisation_offers_only_models_every_file_has() {
    let files = vec![
        (
            Some(ORG_A.to_owned()),
            loaded(&["claude-opus-5-5", "claude-haiku-5-5"], 500),
        ),
        (
            Some(ORG_B.to_owned()),
            loaded(&["claude-opus-5-5", "claude-sonnet-5-5"], 900),
        ),
        (None, loaded(&["claude-opus-5-5"], 100)),
    ];
    let l = claude::choose(files, None).unwrap();
    assert_eq!(
        l.models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        ["claude-opus-5-5"]
    );
    assert_eq!(l.fetched_at_ms, Some(900));
    let none = vec![
        (None, loaded(&["claude-opus-5-5"], 1)),
        (None, loaded(&["claude-haiku-5-5"], 2)),
    ];
    assert!(claude::choose(none, None).is_err());
}

#[test]
fn claude_locate_reads_the_signed_in_organisation_from_the_config() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join(".claude.json"),
        format!(r#"{{"oauthAccount":{{"organizationUuid":"{ORG_A}"}}}}"#),
    )
    .unwrap();
    let src = claude::locate(Some(home.path())).unwrap();
    if std::env::var_os("CLAUDE_CONFIG_DIR").is_none_or(|v| v.is_empty()) {
        assert_eq!(src.org.as_deref(), Some(ORG_A));
    }
}

#[test]
fn catalog_files_pick_up_their_organisation_from_name_or_content() {
    let dir = tempfile::tempdir().unwrap();
    let body = |fetched: u64, label: &str| {
        CLAUDE_JSON
            .replace("1796199835313", &fetched.to_string())
            .replace("Opus 5.5", label)
    };
    std::fs::write(
        dir.path().join(format!("{ORG_A}-abc-cc.json")),
        body(10, "FromA"),
    )
    .unwrap();
    std::fs::write(
        dir.path().join(format!("{ORG_B}-abc-cc.json")),
        body(99, "FromB"),
    )
    .unwrap();
    let src = claude::ClaudeSource {
        catalog_dir: dir.path().to_path_buf(),
        config_file: None,
        org: Some(ORG_A.to_owned()),
    };
    assert_eq!(claude::load(&src).unwrap().models[0].label, "FromA");
}

#[test]
fn staleness_comes_from_the_cli_catalog_and_the_clock() {
    let mut l = loaded(&["claude-opus-5-5"], 1000);
    l.stale_at_ms = Some(5000);
    let c = build_catalog(AdapterId::Claude, None, Ok(l), 4000);
    assert!(!c.stale);
    assert_eq!((c.fetched_at_ms, c.stale_at_ms), (Some(1000), Some(5000)));
    let mut l = loaded(&["claude-opus-5-5"], 1000);
    l.stale_at_ms = Some(5000);
    assert!(build_catalog(AdapterId::Claude, None, Ok(l), 5001).stale);
    assert!(
        !build_catalog(
            AdapterId::Claude,
            None,
            Ok(loaded(&["claude-opus-5-5"], 1)),
            u64::MAX
        )
        .stale
    );
    let parsed = claude::parse_catalog(
        &CLAUDE_JSON.replace(r#""fetchedAt""#, r#""staleAt":42,"fetchedAt""#),
    )
    .unwrap();
    assert_eq!(parsed.stale_at_ms, Some(42));
}

#[test]
fn untrusted_text_is_cleaned_and_bounded() {
    let long = "x".repeat(500);
    let json = format!(
        r#"{{"fetchedAt":1,"catalog":{{"config":{{"models":[{{"id":"m1","name":"Bad\u0007Name\u001b[31m","description":"{long}","min_claude_code_version":"2.1.1; rm -rf","runtime":{{}}}},
        {{"id":"m2","name":"\u0001\u0002","min_claude_code_version":"2.1.9","runtime":{{}}}}]}}}}}}"#
    );
    let l = claude::parse_catalog(&json).unwrap();
    assert_eq!(l.models[0].label, "BadName[31m");
    assert_eq!(
        l.models[0]
            .description
            .as_deref()
            .map(|d| d.chars().count()),
        Some(200)
    );
    assert_eq!(l.models[0].min_cli_version, None, "not a plain version");
    assert_eq!(
        l.models[1].label, "m2",
        "an empty name falls back to the id"
    );
    assert_eq!(l.models[1].min_cli_version.as_deref(), Some("2.1.9"));
    assert_eq!(clean_text("a\u{0}b\n c", 10).as_deref(), Some("ab c"));
    assert_eq!(clean_text("\u{1}", 10), None);
    let agy = agy::parse_models("m-high\tName\u{7} \u{1b}[0m (High)\n").unwrap();
    assert_eq!(agy.models[0].label, "Name [0m");
}

#[test]
fn oversized_and_broken_catalog_files_are_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let big = format!(
        "{}{}",
        CLAUDE_JSON,
        " ".repeat(usize::try_from(MAX_FILE_BYTES).unwrap() + 1)
    );
    std::fs::write(dir.path().join("big-cc.json"), big).unwrap();
    std::fs::write(dir.path().join("trunc-cc.json"), &CLAUDE_JSON[..40]).unwrap();
    let src = claude::ClaudeSource {
        catalog_dir: dir.path().to_path_buf(),
        config_file: None,
        org: None,
    };
    assert!(claude::load(&src).is_err());
    std::fs::write(dir.path().join("ok-cc.json"), CLAUDE_JSON).unwrap();
    assert_eq!(claude::load(&src).unwrap().models[0].id, "claude-opus-5-5");
    // Many models are capped.
    let many: String = (0..400)
        .map(|i| format!(r#"{{"id":"m{i}","runtime":{{}}}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let json = format!(r#"{{"catalog":{{"config":{{"models":[{many}]}}}}}}"#);
    assert_eq!(claude::parse_catalog(&json).unwrap().models.len(), 200);
}

#[test]
fn cache_lookup_serves_stale_entries_and_slow_loads_do_not_block_other_agents() {
    let cache: CatalogCache<AdapterId, u32> = CatalogCache::new();
    let c = |_| (not_installed(AdapterId::Claude), Duration::ZERO);
    assert!(matches!(cache.lookup(AdapterId::Claude, &1), Lookup::Miss));
    cache.get_or_load(AdapterId::Claude, &1, false, c);
    assert!(
        matches!(cache.lookup(AdapterId::Claude, &1), Lookup::Stale(_)),
        "zero TTL is stale at once"
    );
    assert!(
        matches!(cache.lookup(AdapterId::Claude, &2), Lookup::Miss),
        "a changed key is a miss, not stale"
    );
    cache.get_or_load(AdapterId::Claude, &1, true, |_| {
        (not_installed(AdapterId::Claude), Duration::from_secs(60))
    });
    assert!(matches!(
        cache.lookup(AdapterId::Claude, &1),
        Lookup::Fresh(_)
    ));

    // While Agy is loading (slowly), Claude loads without waiting for it.
    let cache = std::sync::Arc::new(CatalogCache::<AdapterId, u32>::new());
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let slow = {
        let cache = std::sync::Arc::clone(&cache);
        std::thread::spawn(move || {
            cache.get_or_load(AdapterId::Agy, &1, false, |_| {
                started_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                (not_installed(AdapterId::Agy), Duration::from_secs(60))
            });
        })
    };
    started_rx.recv().unwrap();
    let fast = cache.get_or_load(AdapterId::Claude, &1, false, |_| {
        (not_installed(AdapterId::Claude), Duration::from_secs(60))
    });
    assert_eq!(fast.agent, AdapterId::Claude);
    // A background refresh of the busy agent returns at once instead of queueing behind it.
    let ran = Cell::new(false);
    cache.refresh_unless_running(AdapterId::Agy, &1, |_| {
        ran.set(true);
        (not_installed(AdapterId::Agy), Duration::ZERO)
    });
    assert!(!ran.get());
    release_tx.send(()).unwrap();
    slow.join().unwrap();
}
