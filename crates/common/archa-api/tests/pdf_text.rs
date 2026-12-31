//! PDF export of the "Hero Board" fixture: curved text as vector letters on the arc, glow, per-span
//! colours and the renderer's layout. The numbers below are what the TS layout gives that board.

use std::io::Read;

use archa_api::dto::{ExportDocumentRequest, NodeGeometry};
use archa_api::{Api, JobId};
use archa_export::{ExportFormat, QualityPreset};

fn fixture(name: &str) -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../archa-storage/tests/fixtures/legacy")
        .join(name)
        .display()
        .to_string()
}

fn geometry(api: &Api, id: &archa_api::Id) -> Vec<NodeGeometry> {
    let doc = api.get_document(id).unwrap();
    let ids = |name: &str| {
        doc.nodes
            .values()
            .find(|n| n.base().name == name)
            .map(|n| n.base().id.clone())
            .unwrap()
    };
    let g = |name: &str, x, y, width, height| NodeGeometry {
        id: ids(name),
        x,
        y,
        width,
        height,
    };
    vec![
        g("Headline", 24.0, 24.0, 373.0, 97.0),
        g("Flex Swatch", 186.67, 40.5, 146.67, 64.0),
        g("Corner Badge", 420.0, 16.0, 64.0, 32.0),
    ]
}

/// Inflates every FlateDecode stream so the content operators can be read.
fn streams(pdf: &[u8]) -> String {
    let mut out = String::new();
    let mut at = 0;
    while let Some(i) = pdf[at..]
        .windows(7)
        .position(|w| w == b"stream\n" || w == b"stream\r")
    {
        let mut start = at + i + 7;
        if pdf[start - 1] == b'\r' {
            start += 1;
        }
        let end = pdf[start..]
            .windows(9)
            .position(|w| w == b"endstream")
            .map_or(pdf.len(), |p| start + p);
        let mut text = String::new();
        if flate2::read::ZlibDecoder::new(&pdf[start..end])
            .read_to_string(&mut text)
            .is_ok()
        {
            out.push_str(&text);
        }
        at = end + 9;
    }
    out
}

#[test]
fn hero_board_headline_is_curved_vector_text_with_glow() {
    let api = Api::in_memory().unwrap();
    let opened = api.open_document(&fixture("all-nodes.archa")).unwrap();
    let id = opened.summary.id;
    let dir = tempfile::tempdir().unwrap();
    let frame = {
        let doc = api.get_document(&id).unwrap();
        doc.nodes
            .values()
            .find(|n| n.base().name == "Hero Board")
            .unwrap()
            .base()
            .id
            .clone()
    };
    let export = |geometry: Option<Vec<NodeGeometry>>, name: &str| {
        let path = dir.path().join(name);
        api.export_document_to_file(
            &ExportDocumentRequest {
                id: id.clone(),
                format: ExportFormat::Pdf,
                quality: QualityPreset::Standard,
                path: path.display().to_string(),
                job_id: JobId::parse(name).unwrap(),
                node_ids: Some(vec![frame.clone()]),
                quality_override: None,
                geometry,
            },
            &mut |_| {},
        )
        .unwrap();
        std::fs::read(path).unwrap()
    };
    let pdf = export(Some(geometry(&api, &id)), "hero-a");
    assert!(
        pdf.len() < 120_000,
        "glow must stay light: {} bytes",
        pdf.len()
    );
    let content = streams(&pdf);
    std::fs::write(std::env::temp_dir().join("hero-a.txt"), &content).ok();
    // Letters are rotated individually: many text matrices with a non-zero skew term.
    let rotated = content
        .lines()
        .filter(|l| l.contains(" Tm ") && !l.contains("1.00000 0.00000 -0.00000 1.00000"))
        .count();
    assert!(
        rotated > 20,
        "one rotated text object per letter, got {rotated}"
    );
    // The glow is outline passes (render mode 1), not a raster.
    assert!(content.contains("1 Tr"), "glow passes are stroked text");
    assert!(
        !content.contains("/Subtype /Image")
            || pdf.windows(6).filter(|w| w == b"/Image").count() < 4
    );
    // The renderer's layout moves the swatch: a stale file and a synced one differ.
    let stale = export(None, "hero-b");
    assert_ne!(streams(&stale), content);
    std::fs::write(std::env::temp_dir().join("hero-a.pdf"), &pdf).ok();
}
