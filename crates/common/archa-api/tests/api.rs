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
        node_ids: None,
        quality_override: None,
        geometry: None,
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
    assert_eq!(api.run_agent(&req).unwrap_err().code(), "ai");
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
    assert!(
        api.list_tools().iter().any(|t| t.name == "browser"),
        "unified Electron `browser` tool must be registered when browser is injected"
    );
}

#[test]
fn electron_named_ai_tools_are_registered_and_callable() {
    // Inject a fake worker runner so `delegate` never spawns a real agent CLI on PATH.
    let api = Api::in_memory()
        .unwrap()
        .with_worker_runner(Arc::new(|_wid, task| Ok(format!("done: {task}"))));
    let names: Vec<_> = api.list_tools().into_iter().map(|t| t.name).collect();
    for expected in [
        "get_state",
        "list_documents",
        "open_document",
        "new_document",
        "save_document",
        "export_svg",
        "inspect",
        "say",
        "set_plan",
        "done",
        "remember",
        "forget",
        "recall",
        "delegate",
        "wait_workers",
        "tell_worker",
        "generate_image",
    ] {
        assert!(names.contains(&expected), "missing MCP tool `{expected}`");
    }

    let plan = api
        .call_tool(
            None,
            "set_plan",
            json!({ "steps": ["Inspect", "Build", "Verify"] }),
        )
        .unwrap();
    assert_eq!(plan["steps"].as_array().unwrap().len(), 3);

    api.call_tool(
        None,
        "remember",
        json!({ "key": "tone", "text": "minimal" }),
    )
    .unwrap();
    let recalled = api
        .call_tool(None, "recall", json!({ "query": "mini" }))
        .unwrap();
    assert_eq!(recalled.as_array().unwrap().len(), 1);
    api.call_tool(None, "forget", json!({ "key": "tone" }))
        .unwrap();

    let worker = api
        .call_tool(
            None,
            "delegate",
            json!({ "name": "hero", "task": "design hero" }),
        )
        .unwrap();
    let wid = worker["threadId"].as_str().unwrap().to_owned();
    let told = api
        .call_tool(
            None,
            "tell_worker",
            json!({ "worker": wid, "message": "use indigo" }),
        )
        .unwrap();
    assert_eq!(told["queued"], true);
    let waited = api
        .call_tool(None, "wait_workers", json!({ "timeoutSec": 5 }))
        .unwrap();
    assert_eq!(waited["workers"].as_array().unwrap().len(), 1);
    let status = waited["workers"][0]["status"].as_str().unwrap();
    assert!(
        status == "done" || status == "failed",
        "expected delegated worker to reach terminal state, got {status}"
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

fn fixture_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("archa-storage")
        .join("tests")
        .join("fixtures")
        .join("legacy")
        .join(name)
}

#[test]
fn reopening_saved_legacy_file_allocates_new_id_and_preserves_store_copy() {
    let data_dir = tempfile::tempdir().unwrap();
    let deck = fixture_path("deck.archa");

    let api1 = Api::open_in_dir(data_dir.path()).unwrap();
    let first = api1.open_document(deck.to_str().unwrap()).unwrap();
    let stored_id = first.summary.id.clone();
    api1.save_document(Some(stored_id.as_str()), None).unwrap();
    drop(api1);

    // Fresh workspace (simulates app restart): stored copy is in SQLite, not in memory.
    let api2 = Api::open_in_dir(data_dir.path()).unwrap();
    let second = api2.open_document(deck.to_str().unwrap()).unwrap();
    assert_ne!(
        second.summary.id, stored_id,
        "reopening a saved .archa must allocate a fresh id instead of reusing the store id"
    );

    let list = api2.list_documents().unwrap();
    assert_eq!(list.len(), 2, "both legacy and store copy must be visible");
    assert!(
        list.iter()
            .any(|d| d.id == stored_id && d.source == archa_api::DocumentSource::Store)
    );
    assert!(
        list.iter()
            .any(|d| d.id == second.summary.id && d.source == archa_api::DocumentSource::Legacy)
    );

    // Saving the reopened copy does not overwrite the stored copy.
    api2.save_document(Some(second.summary.id.as_str()), None)
        .unwrap();
    assert!(api2.get_document(&stored_id).is_ok());
    assert!(api2.get_document(&second.summary.id).is_ok());
}

#[test]
fn save_document_allows_legacy_document_opened_with_warnings() {
    let data_dir = tempfile::tempdir().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("warn.archa");

    // Minimal valid v5 .archa archive where the page root references a missing child id -> non-fatal warning.
    let bytes = {
        use std::io::Write;
        let buf = Vec::new();
        let cursor = std::io::Cursor::new(buf);
        let mut zip = zip::ZipWriter::new(cursor);
        let opts = zip::write::SimpleFileOptions::default();
        let manifest = json!({
            "format": "archa",
            "id": "docwarn01",
            "name": "Warn Deck",
            "formatVersion": 5,
            "createdWith": "electron-test",
            "pages": [{ "id": "pg1", "name": "Page 1", "rootId": "root1", "entry": "pages/page-1.json" }]
        });
        zip.start_file("manifest.json", opts).unwrap();
        zip.write_all(manifest.to_string().as_bytes()).unwrap();
        let doc = json!({ "variables": [], "comments": [] });
        zip.start_file("document.json", opts).unwrap();
        zip.write_all(doc.to_string().as_bytes()).unwrap();
        let page = json!({
            "nodes": {
                "root1": {
                    "id": "root1",
                    "type": "page",
                    "name": "Page 1",
                    "parentId": null,
                    "children": ["missing-child"],
                    "x": 0,
                    "y": 0,
                    "width": 0,
                    "height": 0,
                    "rotation": 0,
                    "opacity": 1,
                    "visible": true,
                    "locked": false
                }
            }
        });
        zip.start_file("pages/page-1.json", opts).unwrap();
        zip.write_all(page.to_string().as_bytes()).unwrap();
        zip.finish().unwrap().into_inner()
    };
    std::fs::write(&path, bytes).unwrap();

    let api = Api::open_in_dir(data_dir.path()).unwrap();
    let opened = api.open_document(path.to_str().unwrap()).unwrap();
    let report = opened.report.expect("legacy open should return a report");
    assert!(
        !report.warnings.is_empty(),
        "expected non-fatal structural warning on dangling child"
    );

    let saved = api
        .save_document(Some(opened.summary.id.as_str()), None)
        .unwrap();
    assert_eq!(saved.source, archa_api::DocumentSource::Store);
    assert!(api.get_document(&saved.id).is_ok());
}

#[test]
fn export_svg_mcp_tool_matches_electron_name_and_fails_without_fallback() {
    let api = Api::in_memory().unwrap();
    let doc = api.create_document("Poster").unwrap();
    assert!(
        api.list_tools().iter().any(|t| t.name == "export_svg"),
        "export_svg MCP tool must be registered with exact Electron name"
    );
    let created = api
        .call_tool(
            Some(doc.id().as_str()),
            "create_node",
            json!({
                "node": { "type": "frame", "name": "Hero", "width": 800, "height": 600 }
            }),
        )
        .unwrap();
    let frame_id = created["id"].as_str().unwrap();
    let svg = api
        .call_tool(
            Some(doc.id().as_str()),
            "export_svg",
            json!({ "node": frame_id }),
        )
        .unwrap();
    let markup = svg.as_str().expect("export_svg returns SVG string");
    assert!(markup.starts_with("<svg ") && markup.ends_with("</svg>"));

    // Missing node must fail immediately with no fallback/retry.
    let err = api
        .call_tool(
            Some(doc.id().as_str()),
            "export_svg",
            json!({ "node": "does-not-exist" }),
        )
        .unwrap_err();
    assert_eq!(err.code(), "tool");
}
