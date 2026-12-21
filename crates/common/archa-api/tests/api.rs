use std::sync::Arc;

use archa_api::dto::{AgentRunRequest, ExportDocumentRequest};
use archa_api::{Api, ApiError, BrowserControl, ExportFormat, JobId, QualityPreset, ToolError};
use serde_json::json;

#[test]
fn create_list_get_delete() {
    let api = Api::in_memory().unwrap();
    let doc = api.create_document("Deck").unwrap();
    assert_eq!(api.list_documents().unwrap().len(), 1);
    assert_eq!(api.get_document(doc.id()).unwrap().name(), "Deck");
    assert!(api.delete_document(doc.id()).unwrap());
    assert!(matches!(
        api.get_document(doc.id()),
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
    let out = api
        .call_tool(Some(doc.id().as_str()), "list_frames", json!({}))
        .unwrap();
    assert_eq!(out["frames"].as_array().unwrap().len(), 0);
    let tools = api.list_tools();
    assert!(tools.iter().any(|t| t.name == "list_frames"));
    assert!(
        tools.iter().all(|t| !t.name.starts_with("browser_")),
        "no browser injected, no browser tools"
    );
}

fn request(doc: &archa_api::Document, path: &std::path::Path, job: &str) -> ExportDocumentRequest {
    ExportDocumentRequest {
        id: doc.id().clone(),
        format: ExportFormat::Pdf,
        quality: QualityPreset::Draft,
        path: path.display().to_string(),
        job_id: JobId::parse(job).unwrap(),
    }
}

#[test]
fn unported_features_report_not_implemented() {
    let api = Api::in_memory().unwrap();
    let doc = api.create_document("Deck").unwrap();
    // empty document -> export error, not a panic
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.pdf");
    let err = api
        .export_document_to_file(&request(&doc, &out, "job-1"), &mut |_| {})
        .unwrap_err();
    assert_eq!(err.code(), "export");
    assert!(!out.exists());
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

#[test]
fn a_finished_job_id_can_be_reused_and_unknown_jobs_cannot_be_cancelled() {
    let api = Api::in_memory().unwrap();
    let doc = api.create_document("Deck").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let req = request(&doc, &dir.path().join("a.pdf"), "same-job");
    assert!(api.export_document_to_file(&req, &mut |_| {}).is_err());
    // the failed run released its id: starting it again reports the export error, not `job_running`
    let again = api.export_document_to_file(&req, &mut |_| {}).unwrap_err();
    assert_eq!(again.code(), "export");
    assert!(!api.cancel_export(&JobId::parse("same-job").unwrap()));
}

#[test]
fn progress_events_carry_the_job_id() {
    let api = Api::in_memory().unwrap();
    let doc = api.create_document("Deck").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut seen = Vec::new();
    let _ =
        api.export_document_to_file(&request(&doc, &dir.path().join("a.pdf"), "j-7"), &mut |p| {
            seen.push(p.job_id.to_string());
        });
    // an empty document fails before any renderer reports, but `load` is always first
    assert_eq!(seen, vec!["j-7"]);
}

struct Missing;

impl BrowserControl for Missing {
    fn navigate(&self, _: &str) -> archa_api::ToolResult<()> {
        Err(ToolError::BrowserUnavailable)
    }
    fn click(&self, _: &str) -> archa_api::ToolResult<()> {
        Err(ToolError::BrowserUnavailable)
    }
    fn type_text(&self, _: &str, _: &str) -> archa_api::ToolResult<()> {
        Err(ToolError::BrowserUnavailable)
    }
    fn screenshot(&self, _: bool) -> archa_api::ToolResult<Vec<u8>> {
        Err(ToolError::BrowserUnavailable)
    }
    fn read_source(&self) -> archa_api::ToolResult<String> {
        Err(ToolError::BrowserUnavailable)
    }
}

#[test]
fn injecting_a_browser_enables_the_browser_tools() {
    let api = Api::in_memory().unwrap().with_browser(Arc::new(Missing));
    assert!(
        api.list_tools()
            .iter()
            .any(|t| t.name == "browser_navigate")
    );
}

#[test]
fn document_tools_need_a_document_and_global_tools_do_not() {
    let api = Api::in_memory().unwrap().with_browser(Arc::new(Missing));
    // a document-scoped tool without a document (and no active document)
    let err = api.call_tool(None, "list_frames", json!({})).unwrap_err();
    assert_eq!(err.code(), "not_found");
    // a global tool needs no document; this host's browser says it is unavailable
    let err = api
        .call_tool(
            None,
            "browser_navigate",
            json!({ "url": "https://example.com" }),
        )
        .unwrap_err();
    assert!(matches!(err, ApiError::Tool(ToolError::BrowserUnavailable)));
    // unknown names stay unknown
    let err = api.call_tool(None, "nope", json!({})).unwrap_err();
    assert!(matches!(err, ApiError::Tool(ToolError::Unknown(_))));
}
