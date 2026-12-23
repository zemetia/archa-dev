use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use archa_api::dto::{ExportWebsiteRequest, ImportCaptureRequest};
use archa_api::{Api, BrowserControl, JobId, ToolError, ToolResult};
use archa_models::Node;
use serde_json::{Value, json};

struct MockBrowser {
    last_url: Mutex<Option<String>>,
    payload: String,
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
        Ok(String::new())
    }
    fn run_action(&self, action: &str, input: &Value) -> ToolResult<Value> {
        match action {
            "resize" => Ok(json!({ "ok": true })),
            "evaluate" => {
                let expr = input
                    .get("expression")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if let Some(after_o) = expr.split("const o = ").nth(1) {
                    let start: usize = after_o
                        .split(';')
                        .next()
                        .unwrap_or("0")
                        .trim()
                        .parse()
                        .unwrap_or(0);
                    let utf16: Vec<u16> = self.payload.encode_utf16().collect();
                    let start = start.min(utf16.len());
                    let mut end = (start + 256 * 1024).min(utf16.len());
                    if end > start
                        && end < utf16.len()
                        && (0xD800..=0xDBFF).contains(&utf16[end - 1])
                    {
                        end -= 1;
                    }
                    let slice = String::from_utf16(&utf16[start..end]).unwrap_or_default();
                    Ok(json!({ "result": { "value": slice } }))
                } else if expr.contains("delete window.__archaCapture") {
                    Ok(json!({ "result": { "value": true } }))
                } else if expr.contains("__archaCapture = __out") {
                    Ok(json!({ "result": { "value": self.payload.len() } }))
                } else {
                    Ok(json!({ "result": { "value": 900 } }))
                }
            }
            _ => Err(ToolError::BrowserUnavailable),
        }
    }
}

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../archa-storage/tests/fixtures/legacy")
        .join(name)
}

#[test]
fn export_website_roundtrips_electron_all_nodes_fixture_into_slug_subdir() {
    let api = Api::in_memory().unwrap();
    let fixture = fixture_path("all-nodes.archa");
    let opened = api
        .open_document(fixture.to_str().unwrap())
        .expect("open Electron all-nodes.archa fixture");
    let tmp = tempfile::tempdir().unwrap();
    let picked = tmp.path().join("picked");
    std::fs::create_dir_all(&picked).unwrap();
    std::fs::write(picked.join("index.html"), "sentinel").unwrap();

    let mut progress_count = 0_usize;
    let outcome = api
        .export_website_to_dir(
            &ExportWebsiteRequest {
                id: opened.summary.id,
                dir: picked.display().to_string(),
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
    // Must NOT overwrite existing index.html in picked directory.
    assert_eq!(
        std::fs::read_to_string(picked.join("index.html")).unwrap(),
        "sentinel"
    );

    let site_dir = picked.join("all-nodes");
    assert_eq!(PathBuf::from(&outcome.dir), site_dir);
    assert!(site_dir.join("index.html").exists());
    assert!(site_dir.join("styles.css").exists());
    let zip_path = PathBuf::from(outcome.zip.as_deref().expect("zip path"));
    assert_eq!(zip_path, picked.join("all-nodes.zip"));
    assert!(zip_path.exists());

    let html = std::fs::read_to_string(site_dir.join("index.html")).unwrap();
    let css = std::fs::read_to_string(site_dir.join("styles.css")).unwrap();
    assert!(html.contains("data-archa-width="));
    assert!(html.contains("<link rel=\"stylesheet\" href=\"styles.css\">"));
    assert!(html.contains("<main class=\"archa-page\">"));
    assert!(css.contains("box-sizing: border-box"));
    assert!(css.contains("display: grid"));
    assert!(css.contains("grid-template-columns: repeat(3,"));
    assert!(css.contains("column-gap: 16px"));
    assert!(css.contains("row-gap: 12px"));
    assert!(css.contains("box-shadow:"));
    assert!(css.contains("linear-gradient("));
    assert!(css.contains("backdrop-filter: blur("));
    assert!(css.contains("font-family:"));
    assert!(outcome.files >= 2);
    assert!(outcome.bytes > 0);

    // Verify zip archive contains index.html and styles.css.
    let zip_file = std::fs::File::open(&zip_path).unwrap();
    let mut archive = zip::ZipArchive::new(zip_file).unwrap();
    let mut entry_names = Vec::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i).unwrap();
        let name = entry.name().unwrap().into_owned();
        entry_names.push(name);
    }
    assert!(entry_names.iter().any(|n| n == "index.html"));
    assert!(entry_names.iter().any(|n| n == "styles.css"));
}

fn sample_capture_payload() -> String {
    json!({
        "url": "https://example.com",
        "title": "Captured",
        "viewport": { "width": 1440, "height": 900 },
        "height": 1200,
        "sections": [
            {
                "i": 0, "name": "Hero", "tag": "section",
                "path": "body > section:nth-child(1)",
                "x": 0, "y": 0, "w": 1440, "h": 600,
                "copy": [{ "tag": "h1", "text": "Welcome" }]
            },
            {
                "i": 1, "name": "Details", "tag": "section",
                "path": "body > section:nth-child(2)",
                "x": 0, "y": 600, "w": 1440, "h": 600,
                "copy": [{ "tag": "p", "text": "Second section" }]
            }
        ],
        "tokens": { "background": "#ffffff" },
        "assets": [],
        "layout": {
            "x": 0, "y": 0, "w": 1440, "h": 1200, "tag": "body",
            "fills": [{ "type": "solid", "color": "#ffffff" }],
            "strokes": [], "sides": {}, "effects": [],
            "radius": 0, "opacity": 1, "clip": false,
            "children": [
                {
                    "k": "text", "x": 80, "y": 100, "w": 400, "h": 48,
                    "text": "Welcome", "font": "geistSans",
                    "size": 40, "weight": 700, "lh": 1.2, "ls": -1,
                    "color": "#111111", "align": "left", "lines": 1, "spans": []
                },
                {
                    "k": "img", "x": 80, "y": 180, "w": 16, "h": 16,
                    "src": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
                    "fit": "fit", "radius": 0, "opacity": 1, "alt": "Pixel"
                },
                {
                    "k": "img", "x": 120, "y": 180, "w": 16, "h": 16,
                    "src": "javascript:alert(1)",
                    "fit": "fit", "radius": 0, "opacity": 1, "alt": "Bad"
                },
                {
                    "k": "text", "x": 80, "y": 720, "w": 300, "h": 24,
                    "text": "Second section", "font": "Inter",
                    "size": 16, "weight": 400, "lh": 1.4, "ls": 0,
                    "color": "#444444", "align": "left", "lines": 1, "spans": []
                }
            ]
        },
        "boxes": 4,
        "truncated": false
    })
    .to_string()
}

#[test]
fn import_capture_and_capture_mcp_tools_use_measured_layout_path() {
    let browser = Arc::new(MockBrowser {
        last_url: Mutex::new(None),
        payload: sample_capture_payload(),
    });
    let api = Api::in_memory().unwrap().with_browser(browser.clone());

    let names: Vec<&str> = api.list_tools().into_iter().map(|t| t.name).collect();
    assert!(names.contains(&"capture"));
    assert!(names.contains(&"import_capture"));

    let doc = api.create_document("Capture Target").unwrap();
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
                section: None,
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
            section: Some(1),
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
    assert_eq!(out.texts, 1);
    assert_eq!(out.images, 1);
    assert_eq!(out.dropped, 1);

    let updated = api.get_document(&doc.meta.id).unwrap();
    let root = updated.node(&out.root_id).unwrap();
    assert_eq!(root.base().x, 40.0);
    assert_eq!(root.base().y, 20.0);
    assert!(
        updated
            .nodes
            .values()
            .any(|n| matches!(n, Node::Text(t) if t.text == "Welcome" && t.font_family == "Geist"))
    );
    assert!(
        !updated
            .nodes
            .values()
            .any(|n| matches!(n, Node::Text(t) if t.text == "Second section"))
    );
}
