use archa_glossary::{Glossary, GlossaryDomain};
use serde_json::json;

#[test]
fn embedded_seed_is_valid_and_complete() {
    let glossary = Glossary::load_embedded().expect("embedded glossary seed failed validation");
    assert_eq!(glossary.len(), 1100, "expected 1,100 seed entries");

    let all = glossary.list(None);
    assert_eq!(all.total, 1100);

    let design = glossary.list(Some(GlossaryDomain::Design));
    assert_eq!(design.total, 749, "expected 749 design entries");

    let svg = design
        .categories
        .iter()
        .find(|c| c.category == "svg-vector")
        .expect("expected svg-vector category");
    assert_eq!(svg.count, 132, "expected 132 svg-vector entries");

    let db = glossary.list(Some(GlossaryDomain::Database));
    assert_eq!(db.total, 351, "expected 351 database entries");
}

#[test]
fn search_ranks_exact_and_relevant_matches_first() {
    let glossary = Glossary::builtin();

    let res = glossary.search(
        "linearGradient",
        Some(GlossaryDomain::Design),
        None,
        Some(5),
    );
    assert_ne!(res.len(), 0);
    assert_eq!(res[0].id, "svg-effect-linear-gradient");

    let db_res = glossary.search(
        "b-tree index",
        Some(GlossaryDomain::Database),
        None,
        Some(5),
    );
    assert_ne!(db_res.len(), 0);
    assert_eq!(db_res[0].id, "btree-index");

    let btree_res = glossary.search("btree", Some(GlossaryDomain::Database), None, Some(5));
    assert!(btree_res.iter().any(|r| r.id == "btree-index"));

    let filtered = glossary.search(
        "",
        Some(GlossaryDomain::Design),
        Some("svg-vector"),
        Some(200),
    );
    assert_eq!(filtered.len(), 132);
}

#[test]
fn get_and_get_many_return_full_entries() {
    let glossary = Glossary::builtin();
    let one = glossary
        .get("btree-index")
        .expect("btree-index should exist");
    assert_eq!(one.domain, GlossaryDomain::Database);
    assert_ne!(one.definition, "");
    assert_ne!(one.prompt_snippet, "");
    assert_ne!(one.avoid, "");

    let many = glossary.get_many(&[
        "btree-index".to_owned(),
        "does-not-exist".to_owned(),
        "svg-effect-linear-gradient".to_owned(),
    ]);
    assert_eq!(many.len(), 2);
    assert_eq!(many[0].id, "btree-index");
    assert_eq!(many[1].id, "svg-effect-linear-gradient");
}

#[test]
fn validation_catches_duplicate_and_dangling_related() {
    let json = r#"[
      {
        "id": "alpha-term",
        "term": "Alpha",
        "aliases": [],
        "domain": "design",
        "category": "color",
        "subcategory": "base",
        "short": "Short alpha",
        "definition": "Def",
        "prompt_snippet": "Use alpha",
        "avoid": "Avoid bad",
        "related": ["missing-id"],
        "tags": ["alpha"],
        "sources": ["https://example.com"]
      },
      {
        "id": "alpha-term",
        "term": "Alpha Dup",
        "aliases": [],
        "domain": "design",
        "category": "color",
        "subcategory": "base",
        "short": "Short alpha dup",
        "definition": "Def",
        "prompt_snippet": "Use alpha",
        "avoid": "Avoid bad",
        "related": ["alpha-term"],
        "tags": ["alpha"],
        "sources": ["https://example.com"]
      }
    ]"#;
    let err = Glossary::from_files(&[("bad.json", json)]).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("duplicate id"), "got: {msg}");
    assert!(msg.contains("dangling related id"), "got: {msg}");
    assert!(msg.contains("self-referencing related id"), "got: {msg}");
}

/// A valid entry with `patch` fields replaced.
fn entry_json(id: &str, patch: &serde_json::Value) -> String {
    let mut entry = serde_json::json!({
        "id": id, "term": "Term", "aliases": [], "domain": "design",
        "category": "color", "subcategory": "base", "short": "Short text",
        "definition": "Def", "prompt_snippet": "Use it", "avoid": "Avoid it",
        "related": [], "tags": ["t"], "sources": ["https://example.com"]
    });
    if let (Some(obj), Some(over)) = (entry.as_object_mut(), patch.as_object()) {
        for (k, v) in over {
            obj.insert(k.clone(), v.clone());
        }
    }
    entry.to_string()
}

fn validation_errors(entries: &[String]) -> String {
    let json = format!("[{}]", entries.join(","));
    Glossary::from_files(&[("t.json", &json)])
        .unwrap_err()
        .to_string()
}

#[test]
fn validation_reports_field_rules() {
    let msg = validation_errors(&[
        entry_json("Bad_Id", &json!({})),
        entry_json(
            "long-short",
            &json!({ "short": "one two three four five six seven eight nine ten eleven twelve thirteen" }),
        ),
        entry_json("bad-source", &json!({ "sources": ["ftp://x"] })),
        entry_json("no-source", &json!({ "sources": [] })),
        entry_json("blank-def", &json!({ "definition": "  " })),
        entry_json("bad-conf", &json!({ "confidence": "certain" })),
        entry_json("bad-cat", &json!({ "category": "Color Theory" })),
        entry_json("dup-tag", &json!({ "tags": ["a", "a", " "] })),
    ]);
    for needle in [
        "id `Bad_Id` is not valid kebab-case",
        "`short` has 13 words",
        "invalid source URL `ftp://x`",
        "`sources` must contain at least one URL",
        "missing or empty field `definition`",
        "invalid confidence `certain`",
        "category `Color Theory` is not valid kebab-case",
        "`tags` repeats `a`",
        "`tags` contains an empty item",
    ] {
        assert!(msg.contains(needle), "missing `{needle}` in:\n{msg}");
    }
}

#[test]
fn parse_error_names_the_file() {
    let err = Glossary::from_files(&[("broken.json", "[{")]).unwrap_err();
    assert!(err.to_string().contains("broken.json"), "got: {err}");
}
