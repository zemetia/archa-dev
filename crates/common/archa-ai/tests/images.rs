//! Unit tests for chat image validation, temp-file cleanup, and per-adapter formatting.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use archa_ai::agent::{
    AdapterId, ChatImageInput, CliRunConfig, MAX_CHAT_IMAGE_BYTES, MAX_CHAT_IMAGES,
    build_cli_command, claude_multimodal_stdin, cleanup_orphan_image_files,
    format_image_paths_note, validate_chat_images, write_temp_images,
};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

fn sample_img(mime: &str, bytes: &[u8]) -> ChatImageInput {
    ChatImageInput {
        mime: mime.to_owned(),
        data: STANDARD.encode(bytes),
    }
}

#[test]
fn validates_supported_formats_and_preserves_order() {
    let inputs = vec![
        sample_img("image/png", b"png-bytes"),
        sample_img("image/jpeg", b"jpg-bytes"),
        sample_img("image/webp", b"webp-bytes"),
        ChatImageInput {
            mime: "image/jpg".to_owned(),
            data: format!("data:image/jpeg;base64,{}", STANDARD.encode(b"alias-bytes")),
        },
    ];
    let validated = validate_chat_images(&inputs).expect("valid images");
    assert_eq!(validated.len(), 4);
    assert_eq!(
        validated
            .iter()
            .map(|v| (v.index, v.mime, v.ext))
            .collect::<Vec<_>>(),
        vec![
            (1, "image/png", "png"),
            (2, "image/jpeg", "jpg"),
            (3, "image/webp", "webp"),
            (4, "image/jpeg", "jpg"),
        ]
    );
    assert_eq!(validated[0].bytes, b"png-bytes");
    assert_eq!(validated[3].bytes, b"alias-bytes");
}

#[test]
fn rejects_bad_format_count_empty_and_oversized_images() {
    // Unsupported MIME (e.g. SVG)
    assert!(validate_chat_images(&[sample_img("image/svg+xml", b"<svg/>")]).is_err());
    // Too many images
    let too_many: Vec<_> = (0..=MAX_CHAT_IMAGES)
        .map(|i| sample_img("image/png", &[u8::try_from(i).unwrap()]))
        .collect();
    assert!(validate_chat_images(&too_many).is_err());
    // Empty / invalid base64
    assert!(
        validate_chat_images(&[ChatImageInput {
            mime: "image/png".to_owned(),
            data: "   ".to_owned(),
        }])
        .is_err()
    );
    assert!(
        validate_chat_images(&[ChatImageInput {
            mime: "image/png".to_owned(),
            data: "!!!not-base64!!!".to_owned(),
        }])
        .is_err()
    );
    // Single image over limit
    let huge = vec![0u8; MAX_CHAT_IMAGE_BYTES + 1];
    assert!(validate_chat_images(&[sample_img("image/png", &huge)]).is_err());
}

#[test]
fn temp_files_are_written_and_cleaned_up_on_drop() {
    let dir = tempfile::tempdir().unwrap();
    let validated = validate_chat_images(&[
        sample_img("image/png", b"p1"),
        sample_img("image/webp", b"w2"),
    ])
    .unwrap();
    let guard = write_temp_images(dir.path(), "run123", &validated).unwrap();
    let paths: Vec<PathBuf> = guard.paths().to_vec();
    assert_eq!(paths.len(), 2);
    assert!(paths[0].ends_with("img-run123-1.png"));
    assert!(paths[1].ends_with("img-run123-2.webp"));
    assert_eq!(std::fs::read(&paths[0]).unwrap(), b"p1");
    assert_eq!(std::fs::read(&paths[1]).unwrap(), b"w2");

    drop(guard);
    assert!(!paths[0].exists());
    assert!(!paths[1].exists());
}

#[test]
fn cleanup_orphan_image_files_removes_only_stale_img_files() {
    let dir = tempfile::tempdir().unwrap();
    let stale = dir.path().join("img-old-1.png");
    let fresh = dir.path().join("img-new-1.png");
    let other = dir.path().join("keep.png");
    std::fs::write(&stale, b"old").unwrap();
    std::fs::write(&fresh, b"new").unwrap();
    std::fs::write(&other, b"keep").unwrap();

    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(&stale)
        .unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(7200))
        .unwrap();
    drop(file);

    cleanup_orphan_image_files(dir.path());
    assert!(!stale.exists());
    assert!(fresh.exists());
    assert!(other.exists());
}

#[test]
fn image_notes_and_claude_stream_json_keep_badge_mapping() {
    let p1 = PathBuf::from("D:/tmp/img-r1-1.png");
    let p2 = PathBuf::from("D:/tmp/img-r1-2.jpg");
    let agy_note = format_image_paths_note(AdapterId::Agy, &[p1.clone(), p2.clone()]);
    assert!(agy_note.contains("view_file"));
    assert!(agy_note.contains("[Image #1]: D:/tmp/img-r1-1.png"));
    assert!(agy_note.contains("[Image #2]: D:/tmp/img-r1-2.jpg"));

    let codex_note = format_image_paths_note(AdapterId::Codex, &[p1, p2]);
    assert!(!codex_note.contains("view_file"));
    assert!(codex_note.contains("[Image #1]: D:/tmp/img-r1-1.png"));
    assert!(codex_note.contains("[Image #2]: D:/tmp/img-r1-2.jpg"));

    let validated = validate_chat_images(&[
        sample_img("image/png", b"a"),
        sample_img("image/jpeg", b"b"),
    ])
    .unwrap();
    let ndjson_line = claude_multimodal_stdin("Compare [Image #1] and [Image #2]", &validated);
    let v: serde_json::Value = serde_json::from_str(ndjson_line.trim()).unwrap();
    assert_eq!(v["type"], "user");
    let blocks = v["message"]["content"].as_array().unwrap();
    assert_eq!(blocks.len(), 5);
    assert_eq!(blocks[0]["text"], "Compare [Image #1] and [Image #2]");
    assert_eq!(blocks[1]["text"], "[Image #1]:");
    assert_eq!(blocks[2]["type"], "image");
    assert_eq!(blocks[2]["source"]["media_type"], "image/png");
    assert_eq!(blocks[3]["text"], "[Image #2]:");
    assert_eq!(blocks[4]["type"], "image");
    assert_eq!(blocks[4]["source"]["media_type"], "image/jpeg");
}

#[test]
fn claude_build_cli_command_switches_to_stream_json_when_images_present() {
    let built = build_cli_command(&CliRunConfig {
        adapter: AdapterId::Claude,
        bin: Some(PathBuf::from("/usr/bin/claude")),
        prompt: "What is in [Image #1]?".to_owned(),
        model: None,
        session_id: None,
        effort: None,
        cwd: None,
        env: Vec::new(),
        extra_args: Vec::new(),
        timeout_ms: None,
        mcp: None,
        include_designer_prompt: false,
        fast_mode: false,
        research: false,
        images: vec![sample_img("image/png", b"hello")],
    })
    .unwrap();
    assert!(
        built
            .args
            .windows(2)
            .any(|w| w[0] == "--input-format" && w[1] == "stream-json")
    );
    let v: serde_json::Value = serde_json::from_str(built.stdin.unwrap().trim()).unwrap();
    assert_eq!(v["message"]["content"][2]["type"], "image");
}

/// Live test with real `agy` (Gemini Helium Medium) reading a generated PNG temp file.
/// Run by hand:
/// `cargo test -p archa-ai --test images live_agy_reads_image -- --ignored --nocapture`
#[test]
#[ignore = "needs the real agy CLI and network"]
fn live_agy_reads_image() {
    // 1x1-style tiny valid PNG? Better: generate a simple red/blue PNG via raw chunks or use fixture.
    // 64x64 solid-red PNG with a blue center square created at test time if fixture missing.
    let fixture = PathBuf::from("D:/cargo-target-img/tmp-test/test.png");
    assert!(fixture.exists(), "missing fixture {}", fixture.display());
    let bytes = std::fs::read(&fixture).expect("read fixture");
    let cfg = CliRunConfig {
        adapter: AdapterId::Agy,
        bin: None,
        prompt:
            "Apa warna background dan warna kotak di tengah [Image #1]? Jawab singkat 1 kalimat."
                .to_owned(),
        model: Some("gemini-helium-medium".to_owned()),
        session_id: None,
        effort: None,
        cwd: None,
        env: Vec::new(),
        extra_args: Vec::new(),
        timeout_ms: Some(90_000),
        mcp: None,
        include_designer_prompt: false,
        fast_mode: false,
        research: false,
        images: vec![sample_img("image/png", &bytes)],
    };
    let out = archa_ai::agent::spawn_and_stream(&cfg, |_| {}).expect("spawn agy");
    println!("final_text={:?} stderr={:?}", out.final_text, out.stderr);
    assert!(!out.failed, "run failed: {}", out.stderr);
    let lower = out.final_text.to_lowercase();
    assert!(
        lower.contains("merah") && lower.contains("biru"),
        "expected red+blue answer, got: {}",
        out.final_text
    );
}
