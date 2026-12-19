use archa_core::{Error, Id};

#[test]
fn new_ids_parse_back() {
    let id = Id::new();
    assert_eq!(Id::parse(id.as_str()).unwrap(), id);
}

#[test]
fn rejects_empty_and_unsafe_ids() {
    assert_eq!(Id::parse(""), Err(Error::InvalidId(String::new())));
    assert!(Id::parse("../etc").is_err());
}

#[test]
fn serialises_as_plain_string() {
    let id = Id::parse("abc-1").unwrap();
    assert_eq!(serde_json::to_string(&id).unwrap(), "\"abc-1\"");
}
