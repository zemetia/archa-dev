use archa_api::dto::AgentRunRequest;
use archa_api::{Api, ApiError, ExportFormat, QualityPreset};
use serde_json::json;

#[test]
fn create_list_get_delete() {
    let api = Api::in_memory().unwrap();
    let doc = api.create_document("Deck").unwrap();
    assert_eq!(api.list_documents().unwrap().len(), 1);
    assert_eq!(api.get_document(&doc.id).unwrap().title, "Deck");
    assert!(api.delete_document(&doc.id).unwrap());
    assert!(matches!(
        api.get_document(&doc.id),
        Err(ApiError::NotFound(_))
    ));
}

#[test]
fn empty_title_is_rejected_before_storage() {
    assert_eq!(
        Api::in_memory()
            .unwrap()
            .create_document(" ")
            .unwrap_err()
            .code(),
        "model"
    );
}

#[test]
fn tools_run_against_stored_documents() {
    let api = Api::in_memory().unwrap();
    let doc = api.create_document("Deck").unwrap();
    let out = api.call_tool(&doc.id, "list_frames", json!({})).unwrap();
    assert_eq!(out["frames"].as_array().unwrap().len(), 0);
    assert_eq!(api.list_tools()[0].name, "list_frames");
}

#[test]
fn unported_features_report_not_implemented() {
    let api = Api::in_memory().unwrap();
    let doc = api.create_document("Deck").unwrap();
    // empty document -> export error, not a panic
    assert_eq!(
        api.export_document(&doc.id, ExportFormat::Pdf, QualityPreset::Draft)
            .unwrap_err()
            .code(),
        "export"
    );
    let req = AgentRunRequest {
        prompt: "hi".into(),
        model: None,
        document: None,
    };
    assert_eq!(api.run_agent(&req).unwrap_err().code(), "not_implemented");
}

#[test]
fn parse_and_inspect() {
    let json = serde_json::to_string(&archa_api::Document::new("Deck")).unwrap();
    let doc = Api::parse_document(&json).unwrap();
    assert_eq!(Api::inspect(&doc).frames, 0);
    assert_eq!(Api::parse_document("{").unwrap_err().code(), "json");
}

#[test]
fn chroma_key_goes_through_the_api() {
    let out = Api::chroma_key(1, 1, vec![0, 255, 0, 255], [0, 255, 0], 0.25).unwrap();
    assert_eq!(out[3], 0);
    assert_eq!(
        Api::chroma_key(2, 2, vec![0; 4], [0, 0, 0], 0.1)
            .unwrap_err()
            .code(),
        "imaging"
    );
}
