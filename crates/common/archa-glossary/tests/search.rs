//! Ranking, filter and limit behaviour of `Glossary::search` over the embedded seed.

use archa_glossary::{Glossary, GlossaryDomain};

fn ids(query: &str, domain: Option<GlossaryDomain>, limit: usize) -> Vec<String> {
    Glossary::builtin()
        .search(query, domain, None, Some(limit))
        .into_iter()
        .map(|s| s.id)
        .collect()
}

#[test]
fn wave_query_puts_wave_terms_first() {
    let hits = ids("wave", Some(GlossaryDomain::Design), 10);
    assert!(hits.len() >= 8, "got {hits:?}");
    assert!(
        hits.iter().take(8).all(|id| id.contains("wave")),
        "top results should all be wave terms: {hits:?}"
    );
}

#[test]
fn exact_term_beats_partial_and_whitespace_case_are_ignored() {
    let a = ids("Wave Amplitude", None, 3);
    let b = ids("   wave    AMPLITUDE ", None, 3);
    assert_eq!(a[0], "svg-wave-amplitude");
    assert_eq!(a, b);
}

#[test]
fn alias_match_finds_entry() {
    let hits = ids("retrowave", None, 3);
    assert_eq!(hits[0], "vaporwave-style");
}

#[test]
fn repeated_tokens_do_not_change_ranking() {
    assert_eq!(ids("wave", None, 15), ids("wave wave wave", None, 15));
}

#[test]
fn single_letter_query_does_not_match_every_definition() {
    // A substring test for "a" would hit nearly all 1,100 entries.
    let hits = Glossary::builtin().search("a", None, None, Some(2000));
    assert!(
        hits.len() < 50,
        "single letter matched {} entries",
        hits.len()
    );
}

#[test]
fn unmatched_query_returns_nothing() {
    assert_eq!(ids("zzqqxxnotaterm", None, 20), Vec::<String>::new());
}

#[test]
fn domain_and_category_filters_apply_to_ranked_results() {
    let g = Glossary::builtin();
    let db = g.search("index", Some(GlossaryDomain::Database), None, Some(50));
    assert!(db.len() > 1, "{db:?}");
    assert!(db.iter().all(|s| s.domain == GlossaryDomain::Database));

    let cat = g.search("wave", None, Some("  SVG-Vector "), Some(50));
    assert!(cat.len() > 1, "{cat:?}");
    assert!(cat.iter().all(|s| s.category == "svg-vector"));
}

#[test]
fn limit_defaults_to_20_and_clamps_to_one_and_total() {
    let g = Glossary::builtin();
    assert_eq!(g.search("", None, None, None).len(), 20);
    assert_eq!(g.search("", None, None, Some(0)).len(), 1);
    assert_eq!(g.search("", None, None, Some(usize::MAX)).len(), g.len());
}

#[test]
fn empty_query_lists_alphabetically() {
    let res = Glossary::builtin().search("", Some(GlossaryDomain::Database), None, Some(50));
    let terms: Vec<&str> = res.iter().map(|s| s.term.as_str()).collect();
    let mut sorted = terms.clone();
    sorted.sort_unstable();
    assert_eq!(terms, sorted);
}

#[test]
fn get_many_skips_repeats() {
    let g = Glossary::builtin();
    let many = g.get_many(&[
        "btree-index".to_owned(),
        " btree-index ".to_owned(),
        "svg-wave-phase".to_owned(),
    ]);
    let got: Vec<&str> = many.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(got, ["btree-index", "svg-wave-phase"]);
}
