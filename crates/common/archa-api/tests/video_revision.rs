//! Studio saves name the revision they started from, so an agent edit that landed in between is never
//! overwritten by the studio's older copy.

use archa_api::Api;
use serde_json::json;

fn setup() -> (tempfile::TempDir, Api, String) {
    let data = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(data.path()).unwrap();
    let out = api
        .call_tool(
            None,
            "video_create",
            json!({
                "name": "Revisions", "aspect": "9:16",
                "shots": [{ "id": "s1", "duration": 4.0, "camera": { "preset": "orbit" },
                            "code": "function renderAt(t, ctx) { ctx.scene.rotation.y = t; }" }]
            }),
        )
        .unwrap();
    let id = out["id"].as_str().unwrap().to_owned();
    (data, api, id)
}

#[test]
fn a_save_from_the_current_revision_is_stored_and_returns_the_next_one() {
    let (_data, api, id) = setup();
    let open = api.video_snapshot(&id).unwrap();
    let mut edited = open.project.clone();
    edited.spec.name = "Renamed in the studio".into();

    let next = api.video_save_if(&edited, &open.revision).unwrap();

    assert_ne!(next, open.revision);
    let after = api.video_snapshot(&id).unwrap();
    assert_eq!(after.project.spec.name, "Renamed in the studio");
    assert_eq!(
        after.revision, next,
        "the returned revision is what the next load reports"
    );
}

#[test]
fn a_save_over_an_agent_edit_is_refused_and_the_agent_edit_stays() {
    let (_data, api, id) = setup();
    let open = api.video_snapshot(&id).unwrap();

    // The agent edits while the studio still holds its copy.
    api.call_tool(
        None,
        "video_update",
        json!({ "id": id, "name": "Named by the agent" }),
    )
    .unwrap();

    let mut stale = open.project.clone();
    stale.spec.fps = 24;
    let err = api.video_save_if(&stale, &open.revision).unwrap_err();

    assert_eq!(err.code(), "conflict");
    let now = api.video_get(&id).unwrap();
    assert_eq!(now.spec.name, "Named by the agent");
    assert_ne!(now.spec.fps, 24, "nothing of the refused save is written");
}

#[test]
fn the_revision_only_changes_when_the_project_does() {
    let (_data, api, id) = setup();
    let a = api.video_snapshot(&id).unwrap();
    let b = api.video_snapshot(&id).unwrap();
    assert_eq!(a.revision, b.revision);

    // Saving the same content again keeps the studio's base valid.
    let same = api.video_save_if(&a.project, &a.revision).unwrap();
    assert_eq!(same, a.revision);
}
