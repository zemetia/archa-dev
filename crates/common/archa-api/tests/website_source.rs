//! A website the UI generated (v1 exporter output) is written as a self-contained folder.

use std::path::{Path, PathBuf};

use archa_api::{Api, ExportFileInput, JobId, SiteAsset, SiteFile, WebsiteSourceRequest};

const PNG_1X1: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

fn request(api: &Api, dir: &Path, optimize: bool) -> WebsiteSourceRequest {
    let doc = api.create_document("Shop").unwrap();
    WebsiteSourceRequest {
        id: doc.id().clone(),
        dir: dir.display().to_string(),
        job_id: JobId::parse(if optimize { "web-src-opt" } else { "web-src-raw" }).unwrap(),
        files: vec![
            SiteFile {
                path: "index.html".to_owned(),
                data: "<!doctype html><link rel=\"stylesheet\" href=\"styles.css\"><img src=\"assets/images/image-1.png\">"
                    .to_owned(),
            },
            SiteFile {
                path: "styles.css".to_owned(),
                data: ".hero { background: url(assets/images/image-1.png); }".to_owned(),
            },
        ],
        assets: vec![SiteAsset {
            from: PNG_1X1.to_owned(),
            path: "assets/images/image-1.png".to_owned(),
            max_width: 400,
            max_height: 300,
        }],
        fonts: Vec::new(),
        google_css: None,
        optimize_images: optimize,
        local_fonts: false,
        zip: true,
    }
}

fn all_text(dir: &Path) -> String {
    let mut out = String::new();
    for name in ["index.html", "styles.css"] {
        out.push_str(&std::fs::read_to_string(dir.join(name)).unwrap());
    }
    out
}

#[test]
fn writes_pages_pictures_and_zip_with_relative_links() {
    let api = Api::in_memory().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let site: PathBuf = tmp.path().join("shop");
    let outcome = api
        .export_website_source(&request(&api, &site, false), &mut |_| {})
        .unwrap();

    assert_eq!(PathBuf::from(&outcome.dir), site);
    assert!(site.join("index.html").is_file());
    assert!(site.join("styles.css").is_file());
    let image = std::fs::read(site.join("assets/images/image-1.png")).unwrap();
    assert!(
        image.starts_with(&[0x89, b'P', b'N', b'G']),
        "the picture is copied, decoded from the data URL"
    );
    let zip = PathBuf::from(outcome.zip.expect("zip beside the folder"));
    assert_eq!(zip, tmp.path().join("shop.zip"));
    assert!(zip.is_file());
    let text = all_text(&site);
    assert!(!text.contains("data:image"), "no inline pictures");
    assert!(
        !text.contains(tmp.path().to_str().unwrap()),
        "no machine paths"
    );
}

#[test]
fn optimized_pictures_still_match_the_links_in_the_pages() {
    let api = Api::in_memory().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let site = tmp.path().join("shop");
    api.export_website_source(&request(&api, &site, true), &mut |_| {})
        .unwrap();
    // Whatever the optimiser renamed the picture to, every link in the pages points at a file that exists.
    let text = all_text(&site);
    let mut linked = 0;
    for part in text.split("assets/images/").skip(1) {
        let name: String = part
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            .collect();
        assert!(
            site.join("assets/images").join(&name).is_file(),
            "dangling link to {name}"
        );
        linked += 1;
    }
    assert_eq!(linked, 2);
}

#[test]
fn missing_pictures_are_reported_not_fatal() {
    let api = Api::in_memory().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let mut req = request(&api, &tmp.path().join("shop"), false);
    req.assets[0].from = "asset:images/gone.png".to_owned();
    let outcome = api.export_website_source(&req, &mut |_| {}).unwrap();
    assert!(outcome.warnings.iter().any(|w| w.contains("missing asset")));
}

#[test]
fn export_files_stay_inside_their_folder() {
    let api = Api::in_memory().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let ok = api
        .write_export_files(
            tmp.path(),
            &[ExportFileInput {
                path: "page.html".to_owned(),
                text: Some("<p>hi</p>".to_owned()),
                base64: None,
            }],
        )
        .unwrap();
    assert_eq!(ok.len(), 1);
    for bad in ["../escape.html", "/abs.html", "a/../../x.html"] {
        let err = api.write_export_files(
            tmp.path(),
            &[ExportFileInput {
                path: bad.to_owned(),
                text: Some("x".to_owned()),
                base64: None,
            }],
        );
        assert!(err.is_err(), "{bad} must be refused");
    }
    assert!(!tmp.path().parent().unwrap().join("escape.html").exists());
}
