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

#[test]
fn place_image_validates_width_and_height_bounds() {
    let api = Api::in_memory().unwrap();
    let doc = api.create_document("Validation").unwrap();
    let doc_id = doc.id().to_string();
    let data_url = encode_data_url(&green_subject_rgba(8, 8), EncodeFormat::Png, 90).unwrap();

    for bad in [json!(0), json!(-10), json!(25_000), json!("NaN")] {
        let res = api.call_tool(
            Some(&doc_id),
            "place_image",
            json!({ "url": data_url, "width": bad }),
        );
        assert!(res.is_err(), "expected width={bad} to be rejected");
    }
}

#[test]
fn place_image_transparent_uneven_without_plugin_places_with_note() {
    let api = Api::in_memory().unwrap();
    let doc = api.create_document("Fallback Note").unwrap();
    let doc_id = doc.id().to_string();

    // 3-colour uneven border so chroma_key fails border_match < 0.5.
    let mut px = vec![0u8; 12 * 12 * 4];
    for y in 0..12 {
        for x in 0..12 {
            let i = (y * 12 + x) * 4;
            match (x + y) % 3 {
                0 => px[i..i + 4].copy_from_slice(&[255, 0, 0, 255]),
                1 => px[i..i + 4].copy_from_slice(&[0, 255, 0, 255]),
                _ => px[i..i + 4].copy_from_slice(&[0, 0, 255, 255]),
            }
        }
    }
    let uneven = RgbaImage::new(12, 12, px).unwrap();
    let data_url = encode_data_url(&uneven, EncodeFormat::Png, 90).unwrap();

    let out = api
        .call_tool(
            Some(&doc_id),
            "place_image",
            json!({ "url": data_url, "transparent": true }),
        )
        .unwrap();
    let notes = out["notes"].as_array().expect("notes array");
    assert_ne!(notes, &Vec::<serde_json::Value>::new());
    assert!(
        notes[0]
            .as_str()
            .unwrap_or_default()
            .contains("chroma key failed")
    );
}

#[test]
fn skills_files_have_no_bom_lf_newlines_and_valid_frontmatter() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();
    let files = [
        ("skills/design-images/SKILL.md", true),
        ("skills/design-images/references/prompts.md", false),
        ("skills/design-transparent/SKILL.md", true),
        ("skills/design-transparent/references/prompts.md", false),
    ];
    for (rel, check_frontmatter) in files {
        let bytes = std::fs::read(root.join(rel)).unwrap();
        assert!(
            !bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
            "{rel} must not start with UTF-8 BOM"
        );
        let text = String::from_utf8(bytes).unwrap().replace("\r\n", "\n");
        assert!(
            text.lines().count() >= 15,
            "{rel} unexpectedly collapsed ({} lines)",
            text.lines().count()
        );
        if check_frontmatter {
            let rest = text
                .strip_prefix("---\n")
                .unwrap_or_else(|| panic!("{rel} missing opening YAML frontmatter"));
            let (fm, _body) = rest
                .split_once("\n---\n")
                .unwrap_or_else(|| panic!("{rel} missing closing YAML frontmatter"));
            assert!(fm.contains("name:"), "{rel} frontmatter missing name:");
            assert!(
                fm.contains("description:"),
                "{rel} frontmatter missing description:"
            );
        }
    }
}

#[test]
fn legacy_image_node_reports_crop_flip_filters_in_import_report() {
    let raw = json!({
        "meta": { "id": "doc-legacy-img", "name": "Legacy Img", "formatVersion": 5, "createdWith": "archadev@1.20.0" },
        "pages": [{ "id": "p1", "name": "Page 1", "rootId": "r1" }],
        "nodes": {
            "r1": {
                "type": "page", "id": "r1", "name": "Page 1", "parentId": null,
                "x": 0, "y": 0, "width": 0, "height": 0, "visible": true, "locked": false,
                "opacity": 1, "rotation": 0, "sizing": { "horizontal": "fixed", "vertical": "fixed" },
                "absolute": false, "meta": {}, "children": ["img1"]
            },
            "img1": {
                "type": "image", "id": "img1", "name": "Photo", "parentId": "r1",
                "x": 0, "y": 0, "width": 100, "height": 100, "visible": true, "locked": false,
                "opacity": 1, "rotation": 0, "sizing": { "horizontal": "fixed", "vertical": "fixed" },
                "absolute": false, "meta": {},
                "src": "data:image/png;base64,",
                "fit": "crop",
                "cornerRadius": 8,
                "flipX": true,
                "flipY": false,
                "crop": { "x": 0.1, "y": 0.1, "width": 0.8, "height": 0.8 },
                "filters": { "brightness": 1.1, "contrast": 1.0, "saturation": 1.0, "grayscale": 0.0, "blur": 2.0 }
            }
        },
        "variables": [],
        "comments": []
    });
    let doc: archa_models::Document = serde_json::from_value(raw.clone()).unwrap();
    let kept = serde_json::to_value(&doc).unwrap();
    let dropped = archa_models::dropped_paths(&raw, &kept);
    assert!(
        dropped.iter().any(|p| p.contains("crop")),
        "expected crop to be explicitly reported, not silently dropped: {dropped:?}"
    );
    assert!(
        dropped.iter().any(|p| p.contains("flipX")),
        "expected flipX to be explicitly reported: {dropped:?}"
    );
    assert!(
        dropped.iter().any(|p| p.contains("filters")),
        "expected filters to be explicitly reported: {dropped:?}"
    );
}

#[test]
fn place_image_transparent_falls_back_to_mock_plugin_sidecar() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};

    let dir = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(dir.path()).unwrap();
    let plugin_dir = dir
        .path()
        .join("plugins")
        .join(archa_api::PLUGIN_ID_BG_REMOVE);
    let bin_dir = plugin_dir.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();

    // Real 4x4 semi-transparent PNG encoded as raw base64 (exact contract of plugins/background-remover/src/main.rs).
    let cut_png = encode_png(&RgbaImage::new(4, 4, [255, 0, 0, 128].repeat(16)).unwrap()).unwrap();
    let cut_b64 = STANDARD.encode(&cut_png);

    let (entrypoint, script_content) = if cfg!(windows) {
        let content = format!(
            "@echo off\r\nmore >nul\r\necho {{\"ok\":true,\"width\":4,\"height\":4,\"modelId\":\"mock\",\"precision\":\"fp32\",\"providerUsed\":\"cpu\",\"rgbaBase64\":\"{cut_b64}\",\"maskBase64\":\"{cut_b64}\",\"loadMs\":1,\"inferMs\":1,\"refineMs\":0,\"totalMs\":2}}\r\n"
        );
        ("bin/mock.cmd", content)
    } else {
        let content = format!(
            "#!/bin/sh\ncat >/dev/null\necho '{{\"ok\":true,\"width\":4,\"height\":4,\"modelId\":\"mock\",\"precision\":\"fp32\",\"providerUsed\":\"cpu\",\"rgbaBase64\":\"{cut_b64}\",\"maskBase64\":\"{cut_b64}\",\"loadMs\":1,\"inferMs\":1,\"refineMs\":0,\"totalMs\":2}}'\n"
        );
        ("bin/mock.sh", content)
    };
    let script_path = plugin_dir.join(entrypoint);
    std::fs::write(&script_path, script_content).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&script_path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script_path, perms).unwrap();
    }
    let manifest = json!({
        "id": archa_api::PLUGIN_ID_BG_REMOVE,
        "version": "0.1.0",
        "name": "Mock BG",
        "description": "mock",
        "license": "MIT",
        "homepage": "https://example.com",
        "platform": if cfg!(windows) { "windows-x86_64" } else { "linux-x86_64" },
        "entrypoint": entrypoint,
        "runtimeLib": "runtime/onnxruntime.dll",
        "capabilities": { "commands": [], "mcpTools": ["remove_background"], "uiActions": [] },
        "files": []
    });
    std::fs::write(plugin_dir.join("plugin.json"), manifest.to_string()).unwrap();
    assert!(api.is_plugin_installed(archa_api::PLUGIN_ID_BG_REMOVE));

    let doc = api.create_document("Mock Fallback").unwrap();
    let doc_id = doc.id().to_string();
    let mut px = vec![0u8; 12 * 12 * 4];
    for y in 0..12 {
        for x in 0..12 {
            let i = (y * 12 + x) * 4;
            match (x + y) % 3 {
                0 => px[i..i + 4].copy_from_slice(&[255, 0, 0, 255]),
                1 => px[i..i + 4].copy_from_slice(&[0, 255, 0, 255]),
                _ => px[i..i + 4].copy_from_slice(&[0, 0, 255, 255]),
            }
        }
    }
    let uneven_url =
        encode_data_url(&RgbaImage::new(12, 12, px).unwrap(), EncodeFormat::Png, 90).unwrap();

    let out = api
        .call_tool(
            Some(&doc_id),
            "place_image",
            json!({ "url": uneven_url, "transparent": true }),
        )
        .unwrap();
    assert_eq!(out["naturalWidth"], 4);
    assert_eq!(out["naturalHeight"], 4);
    let note = out["notes"][0].as_str().unwrap_or_default();
    assert!(
        note.contains("background-remover plugin"),
        "unexpected note: {note}"
    );
}

#[test]
fn place_image_transparent_over_97_percent_restores_original_image() {
    let api = Api::in_memory().unwrap();
    let doc = api.create_document("Restore Original").unwrap();
    let doc_id = doc.id().to_string();

    // Solid green 16x16 image: border_match == 1.0, chroma_key clears 100% (>97%) in place,
    // so `ok == false` MUST restore the untouched opaque green image before placing.
    let solid_green = RgbaImage::new(16, 16, [0, 255, 0, 255].repeat(256)).unwrap();
    let data_url = encode_data_url(&solid_green, EncodeFormat::Png, 90).unwrap();

    let out = api
        .call_tool(
            Some(&doc_id),
            "place_image",
            json!({ "url": data_url, "transparent": true, "keyColor": "green" }),
        )
        .unwrap();
    let note = out["notes"][0].as_str().unwrap_or_default();
    assert!(
        note.contains("97%") || note.contains("100%"),
        "unexpected note: {note}"
    );
    assert!(
        note.contains("placed original image"),
        "unexpected note: {note}"
    );

    let node_id = archa_core::Id::parse(out["id"].as_str().unwrap()).unwrap();
    let updated = api.get_document(doc.id()).unwrap();
    let placed_src = match updated.node(&node_id).unwrap() {
        archa_models::Node::Image(img_node) => img_node.src.as_str(),
        other => panic!("expected image node, got {}", other.type_name()),
    };
    let (decoded, _) = archa_imaging::decode_data_url(placed_src).unwrap();
    assert_eq!(
        decoded.pixels()[3],
        255,
        "restored original pixel must stay opaque, not cleared to alpha 0"
    );
}

#[test]
fn place_image_blocks_private_loopback_and_ssrf_urls() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();

    let api = Api::in_memory().unwrap();
    let doc = api.create_document("SSRF Guard").unwrap();
    let doc_id = doc.id().to_string();

    for bad in [
        format!("http://127.0.0.1:{port}/secret.png"),
        "http://localhost/secret.png".to_owned(),
        "http://sub.localhost/secret.png".to_owned(),
        "http://10.0.0.1/secret.png".to_owned(),
        "http://172.16.0.1/secret.png".to_owned(),
        "http://192.168.1.1/secret.png".to_owned(),
        "http://100.64.0.1/secret.png".to_owned(),
        "http://192.0.0.1/secret.png".to_owned(),
        "http://169.254.169.254/latest/meta-data/".to_owned(),
        "http://[::1]/secret.png".to_owned(),
        "http://[::ffff:127.0.0.1]/secret.png".to_owned(),
        "http://[fc00::1]/secret.png".to_owned(),
        "http://[fe80::1]/secret.png".to_owned(),
        "http://tauri.localhost/secret.png".to_owned(),
    ] {
        let res = api.call_tool(Some(&doc_id), "place_image", json!({ "url": bad }));
        assert!(res.is_err(), "place_image must reject SSRF URL: {bad}");
    }
    assert!(
        listener.accept().is_err(),
        "local listener must NEVER receive a request from place_image"
    );
}
