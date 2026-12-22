use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use archa_api::dto::{ExportWebsiteRequest, ImportCaptureRequest};
use archa_api::{Api, BrowserControl, JobId, ToolResult};
use archa_models::Node;

struct MockBrowser {
    last_url: Mutex<Option<String>>,
    html: String,
}

impl BrowserControl for MockBrowser {
    fn navigate(&self, url: &str) -> ToolResult<()> {
        *self.last_url.lock().unwrap() = Some(url.to_owned());
        Ok(())
    }
    fn click(&self, _selector: &str) -> ToolResult<()> {
        Ok(())
    }
    fn type_text(&self, _selector: &str, _text: &str) -> ToolResult<()> {
        Ok(())
    }
    fn screenshot(&self, _full_page: bool) -> ToolResult<Vec<u8>> {
        Ok(Vec::new())
    }
    fn read_source(&self) -> ToolResult<String> {
        Ok(self.html.clone())
    }
}

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../archa-storage/tests/fixtures/legacy")
        .join(name)
}

#[test]
fn export_website_roundtrips_electron_all_nodes_fixture() {
    let api = Api::in_memory().unwrap();
    let fixture = fixture_path("all-nodes.archa");
    let opened = api
        .open_document(fixture.to_str().unwrap())
        .expect("open Electron all-nodes.archa fixture");
    let tmp = tempfile::tempdir().unwrap();
    let out_dir = tmp.path().join("all-nodes-site");

    let mut progress_count = 0_usize;
    let outcome = api
        .export_website_to_dir(
            &ExportWebsiteRequest {
                id: opened.summary.id,
                dir: out_dir.display().to_string(),
                job_id: JobId::parse("web-fixture-1").unwrap(),
                site_name: Some("All Nodes".to_owned()),
                node_ids: None,
                optimize_images: true,
                zip: true,
            },
            &mut |_| progress_count += 1,
        )
        .expect("export website from Electron fixture");

    assert!(progress_count > 0);
    assert!(out_dir.join("index.html").exists());
    assert!(out_dir.join("styles.css").exists());
    assert!(
        outcome
            .zip
            .as_deref()
            .is_some_and(|p| PathBuf::from(p).exists())
    );
    let html = std::fs::read_to_string(out_dir.join("index.html")).unwrap();
    assert!(html.contains("data-archa-width="));
    assert!(html.contains("<link rel=\"stylesheet\" href=\"styles.css\">"));
    assert!(outcome.bytes > 0);
}

#[test]
fn import_capture_mcp_tool_and_api_sanitize_and_insert_layers() {
    let browser = Arc::new(MockBrowser {
        last_url: Mutex::new(None),
        html: r#"<html><head><title>Captured</title></head><body>
            <h1>Welcome</h1>
            <script>window.pwned = true;</script>
            <p>Safe paragraph</p>
            <a href="javascript:alert(1)">Bad link</a>
            <a href="https://example.com/docs">Docs</a>
            <img src="/assets/hero.png" alt="Hero" onerror="alert(2)">
        </body></html>"#
            .to_owned(),
    });
    let api = Api::in_memory().unwrap().with_browser(browser.clone());

    assert!(
        api.list_tools().iter().any(|t| t.name == "import_capture"),
        "import_capture MCP tool must be registered when BrowserControl is present"
    );

    let doc = api.create_document("Capture Target").unwrap();
    // Unsafe URLs must be rejected before calling the browser.
    for bad in [
        "javascript:alert(1)",
        "file:///etc/passwd",
        "http://169.254.169.254/latest/meta-data/",
        "http://tauri.localhost/index.html",
    ] {
        assert!(
            api.import_capture_url(&ImportCaptureRequest {
                doc_id: Some(doc.meta.id.clone()),
                url: bad.to_owned(),
                viewport: None,
                name: None,
                x: None,
                y: None,
            })
            .is_err(),
            "must reject {bad}"
        );
    }
    assert!(browser.last_url.lock().unwrap().is_none());

    let out = api
        .import_capture_url(&ImportCaptureRequest {
            doc_id: Some(doc.meta.id.clone()),
            url: "example.com".to_owned(),
            viewport: Some("desktop".to_owned()),
            name: None,
            x: Some(40.0),
            y: Some(20.0),
        })
        .unwrap();

    assert_eq!(out.url, "https://example.com");
    assert_eq!(
        browser.last_url.lock().unwrap().as_deref(),
        Some("https://example.com")
    );
    assert!(out.texts >= 3);
    assert_eq!(out.images, 1);

    let updated = api.get_document(&doc.meta.id).unwrap();
    let root = updated.node(&out.root_id).unwrap();
    assert_eq!(root.base().x, 40.0);
    assert_eq!(root.base().y, 20.0);
    assert!(
        updated
            .nodes
            .values()
            .any(|n| matches!(n, Node::Text(t) if t.text == "Welcome"))
    );
    assert!(
        updated
            .nodes
            .values()
            .any(|n| matches!(n, Node::Image(i) if i.src == "https://example.com/assets/hero.png"))
    );
    assert!(
        !updated
            .nodes
            .values()
            .any(|n| matches!(n, Node::Text(t) if t.text.contains("pwned")))
    );
}
