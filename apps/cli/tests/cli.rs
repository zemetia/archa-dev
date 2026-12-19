use std::process::Command;

fn archa() -> Command {
    Command::new(env!("CARGO_BIN_EXE_archa"))
}

#[test]
fn doc_validate_and_inspect_work_on_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("doc.json");
    let json = serde_json::to_string(&archa_api::Document::new("Deck")).unwrap();
    std::fs::write(&file, json).unwrap();

    let ok = archa()
        .args(["doc", "validate"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(ok.status.success());
    let out = archa()
        .args(["doc", "inspect"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"title\": \"Deck\""));
}

#[test]
fn unported_commands_exit_with_code_2() {
    let out = archa().args(["agent", "run", "hello"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn invalid_document_exits_with_code_1() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("bad.json");
    std::fs::write(&file, "{").unwrap();
    assert_eq!(
        archa()
            .args(["doc", "validate"])
            .arg(&file)
            .output()
            .unwrap()
            .status
            .code(),
        Some(1)
    );
}
