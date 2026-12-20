use archa_core::{CancelToken, Error, JobId};

#[test]
fn job_ids_round_trip_and_reject_unsafe_input() {
    let id = JobId::new();
    assert_eq!(JobId::parse(id.as_str()).unwrap(), id);
    assert_eq!(JobId::parse("../x"), Err(Error::InvalidId("../x".into())));
}

#[test]
fn job_id_serialises_as_plain_string() {
    let id = JobId::parse("job-1").unwrap();
    assert_eq!(serde_json::to_string(&id).unwrap(), "\"job-1\"");
}

#[test]
fn cancel_token_clones_share_the_flag() {
    let owner = CancelToken::new();
    let worker = owner.clone();
    assert!(!worker.is_cancelled());
    owner.cancel();
    assert!(worker.is_cancelled());
}
