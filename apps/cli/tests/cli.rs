use std::process::Command;

/// Every run gets a private data dir: tests never touch the real one.
fn archa(data_dir: &std::path::Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_archa"));
    cmd.env("ARCHA_DATA_DIR", data_dir);
    cmd
}

#[test]
fn doc_validate_and_inspect_work_on_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("doc.json");
    let json = serde_json::to_string(&archa_api::Document::new("Deck")).unwrap();
    std::fs::write(&file, json).unwrap();

    let ok = archa(dir.path())
        .args(["doc", "validate"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(ok.status.success());
    let out = archa(dir.path())
        .args(["doc", "inspect"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"name\": \"Deck\""));
}

#[test]
fn unconfigured_agent_run_exits_with_code_1_and_explains_setup() {
    let dir = tempfile::tempdir().unwrap();
    let out = archa(dir.path())
        .args(["agent", "run", "hello"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("Model APIs")
            || stderr.contains("not configured")
            || stderr.contains("No "),
        "unexpected stderr: {stderr}"
    );
}

#[test]
fn invalid_document_exits_with_code_1() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("bad.json");
    std::fs::write(&file, "{").unwrap();
    assert_eq!(
        archa(dir.path())
            .args(["doc", "validate"])
            .arg(&file)
            .output()
            .unwrap()
            .status
            .code(),
        Some(1)
    );
}

#[test]
fn data_dir_flag_creates_the_shared_database() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let out = archa(dir.path())
        .arg("--data-dir")
        .arg(&data)
        .args(["agent", "run", "hello"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(data.join("archa.db").exists());
}
