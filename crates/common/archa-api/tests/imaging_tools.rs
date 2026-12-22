use archa_api::{Api, ChromaKeyRequest, ProcessImageRequest};
use archa_imaging::{EncodeFormat, RgbaImage, encode_data_url, encode_png};
use serde_json::json;

fn green_subject_rgba(w: u32, h: u32) -> RgbaImage {
    let mut px = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let in_box = x >= w / 3 && x < (w * 2) / 3 && y >= h / 3 && y < (h * 2) / 3;
            if in_box {
                px[i..i + 4].copy_from_slice(&[210, 40, 40, 255]);
            } else {
                px[i..i + 4].copy_from_slice(&[0, 255, 0, 255]);
            }
        }
    }
    RgbaImage::new(w, h, px).unwrap()
}

#[test]
fn list_tools_includes_place_image() {
    let api = Api::in_memory().unwrap();
    let names: Vec<&str> = api.list_tools().into_iter().map(|t| t.name).collect();
    assert!(
        names.contains(&"place_image"),
        "missing place_image tool: {names:?}"
    );
}

#[test]
fn chroma_key_image_and_process_image_work() {
    let api = Api::in_memory().unwrap();
    let img = green_subject_rgba(24, 24);
    let data_url = encode_data_url(&img, EncodeFormat::Png, 90).unwrap();

    let keyed = api
        .chroma_key_image(&ChromaKeyRequest {
            src: data_url.clone(),
            color: Some("green".to_owned()),
            tolerance: Some(40.0),
            feather: Some(1.0),
            despill: Some(true),
        })
        .unwrap();
    assert!(keyed.ok, "issues: {:?}", keyed.issues);
    assert!(keyed.png.starts_with("data:image/png;base64,"));
    assert!(keyed.transparent_ratio > 0.5);

    let processed = api
        .process_image(&ProcessImageRequest {
            src: data_url,
            crop_x: Some(0.0),
            crop_y: Some(0.0),
            crop_width: Some(0.5),
            crop_height: Some(0.5),
            flip_x: true,
            flip_y: false,
            grayscale: Some(1.0),
            max_side: Some(16),
            ..ProcessImageRequest::default()
        })
        .unwrap();
    assert_eq!((processed.width, processed.height), (12, 12));
    assert!(processed.data_url.starts_with("data:image/"));
}

#[test]
fn place_image_tool_inserts_layer_and_supports_transparent_keying() {
    let api = Api::in_memory().unwrap();
    let doc = api.create_document("Imaging Test").unwrap();
    let doc_id = doc.id().to_string();

    let img = green_subject_rgba(24, 24);
    let data_url = encode_data_url(&img, EncodeFormat::Png, 90).unwrap();

    let out = api
        .call_tool(
            Some(&doc_id),
            "place_image",
            json!({
                "url": data_url,
                "name": "Hero Cutout",
                "width": 120,
                "transparent": true,
                "keyColor": "green",
            }),
        )
        .unwrap();
    assert_eq!(out["name"], "Hero Cutout");
    assert_eq!(out["width"], 120.0);
    assert_eq!(out["height"], 120.0);

    let updated = api.get_document(doc.id()).unwrap();
    assert_eq!(updated.nodes.len(), 2); // page root + image node
}

#[test]
fn place_image_tool_loads_local_file_and_sets_fill_of() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.png");
    let png_bytes = encode_png(&green_subject_rgba(16, 16)).unwrap();
    std::fs::write(&path, png_bytes).unwrap();

    let api = Api::in_memory().unwrap();
    let doc = api.create_document("Fill Test").unwrap();
    let doc_id = doc.id().to_string();
    let root_id = doc.pages[0].root_id.clone();

    let frame_id = archa_core::Id::new();
    let frame = archa_models::Node::Frame(archa_models::FrameNode {
        base: archa_models::NodeBase {
            id: frame_id.clone(),
            name: "Hero".to_owned(),
            parent_id: Some(root_id.clone()),
            x: 0.0,
            y: 0.0,
            width: 400.0,
            height: 300.0,
            visible: true,
            locked: false,
            opacity: 1.0,
            rotation: 0.0,
            sizing: archa_models::Sizing::default(),
            absolute: false,
            meta: std::collections::BTreeMap::new(),
            bindings: None,
        },
        visual: archa_models::Visual::default(),
        children: Vec::new(),
        corner_radius: 0.0,
        clip: true,
        layout: archa_models::Layout::None,
        gap: 0.0,
        padding: archa_models::Padding::default(),
        align: archa_models::Align::Start,
        justify: archa_models::Justify::Start,
        wrap: 0,
        line_gap: None,
    });
    api.apply_ops(
        doc.id(),
        &[archa_models::Op::Insert {
            parent_id: root_id,
            index: None,
            node: serde_json::to_value(frame).unwrap(),
        }],
    )
    .unwrap();

    let out = api
        .call_tool(
            Some(&doc_id),
            "place_image",
            json!({
                "url": path.to_str().unwrap(),
                "fillOf": "Hero",
                "fit": "crop",
            }),
        )
        .unwrap();
    assert_eq!(out["mode"], "fill");
    assert_eq!(out["id"], frame_id.to_string());

    let updated = api.get_document(doc.id()).unwrap();
    match updated.node(&frame_id).unwrap() {
        archa_models::Node::Frame(f) => {
            assert_eq!(f.visual.fills.len(), 1);
            assert!(matches!(
                f.visual.fills[0],
                archa_models::Paint::Image { .. }
            ));
        }
        other => panic!("expected frame, got {}", other.type_name()),
    }
}
