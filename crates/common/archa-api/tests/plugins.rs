use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::PathBuf,
    thread,
};

use archa_api::{
    Api, ApiError, DEFAULT_PLUGIN_BASE_URL, PLUGIN_ID_BG_REMOVE, PluginCapabilities, PluginFile,
    PluginFileKind, PluginManifest, PluginState, RemoveBackgroundRequest, plugins,
};
use sha2::{Digest, Sha256};

#[test]
fn plugin_catalog_defaults_to_github_releases_and_env_override() {
    let list = plugins::builtin_manifests(DEFAULT_PLUGIN_BASE_URL);
    let bg = list
        .iter()
        .find(|m| m.id == PLUGIN_ID_BG_REMOVE)
        .expect("background-remover plugin must be in catalog");
    assert_eq!(bg.license, "MIT");
    assert!(
        bg.capabilities
            .mcp_tools
            .contains(&"remove_background".to_owned())
    );
    assert!(bg.files.iter().all(|f| f.url.starts_with("https://")));
}

#[test]
fn mcp_tool_hidden_and_refused_when_plugin_not_installed() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(dir.path()).unwrap();

    // Not installed: remove_background MUST NOT appear in tools/list.
    let tools = api.list_tools();
    assert!(!tools.iter().any(|t| t.name == "remove_background"));

    // Calling it directly returns PluginNotInstalled (never auto-installs).
    let err = api
        .remove_background(&RemoveBackgroundRequest::default())
        .expect_err("must fail when plugin not installed");
    assert!(matches!(err, ApiError::PluginNotInstalled(_)));
    assert_eq!(err.code(), "plugin_not_installed");
    assert!(err.to_string().contains("not installed"));
}

#[test]
fn mcp_tool_visible_when_plugin_installed_and_uninstall_removes_it() {
    let dir = tempfile::tempdir().unwrap();
    let api = Api::open_in_dir(dir.path()).unwrap();

    let plugins_dir = api.plugins_dir().unwrap();
    let bg_dir = plugins::plugin_dir(&plugins_dir, PLUGIN_ID_BG_REMOVE);
    fs::create_dir_all(bg_dir.join("bin")).unwrap();
    let manifest = plugins::builtin_manifests(DEFAULT_PLUGIN_BASE_URL)
        .into_iter()
        .next()
        .unwrap();
    fs::write(
        bg_dir.join("plugin.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    fs::write(bg_dir.join(&manifest.entrypoint), b"dummy").unwrap();

    assert!(api.is_plugin_installed(PLUGIN_ID_BG_REMOVE));
    let statuses = api.list_plugins().unwrap();
    assert_eq!(statuses[0].state, PluginState::Installed);
    assert!(
        api.list_tools()
            .iter()
            .any(|t| t.name == "remove_background")
    );

    assert!(api.uninstall_plugin(PLUGIN_ID_BG_REMOVE).unwrap());
    assert!(!api.is_plugin_installed(PLUGIN_ID_BG_REMOVE));
    assert!(
        !api.list_tools()
            .iter()
            .any(|t| t.name == "remove_background")
    );
}

#[test]
fn sha256_file_verifies_expected_digest() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("sample.bin");
    fs::write(&f, b"hello").unwrap();
    assert_eq!(
        plugins::sha256_file(&f).unwrap(),
        "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
    );
}

#[test]
fn builtin_manifest_matches_plugin_json() {
    let manifest_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/background-remover/plugin.json");
    let raw = fs::read_to_string(&manifest_path)
        .expect("plugins/background-remover/plugin.json must be readable");
    let disk: PluginManifest =
        serde_json::from_str(&raw).expect("plugin.json must parse as PluginManifest");

    let builtin = plugins::builtin_manifests(DEFAULT_PLUGIN_BASE_URL)
        .into_iter()
        .find(|m| m.id == PLUGIN_ID_BG_REMOVE)
        .expect("background-remover must exist in builtin_manifests");

    assert_eq!(disk.id, builtin.id);
    assert_eq!(disk.version, builtin.version);
    assert_eq!(disk.platform, builtin.platform);
    assert_eq!(disk.entrypoint, builtin.entrypoint);
    assert_eq!(disk.runtime_lib, builtin.runtime_lib);
    assert_eq!(disk.files.len(), builtin.files.len());
    for (a, b) in disk.files.iter().zip(builtin.files.iter()) {
        assert_eq!(a.path, b.path);
        assert_eq!(a.url, b.url, "url mismatch for {}", a.path);
        assert_eq!(a.bytes, b.bytes, "bytes mismatch for {}", a.path);
        assert_eq!(a.sha256, b.sha256, "sha256 mismatch for {}", a.path);
        assert_eq!(a.kind, b.kind, "kind mismatch for {}", a.path);
        assert_eq!(a.required, b.required, "required mismatch for {}", a.path);
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

fn serve_file_once(body: &'static [u8]) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let mut buf = [0_u8; 2048];
            let _ = s.read(&mut buf);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(body);
        }
    });
    format!("http://127.0.0.1:{port}/asset")
}

#[test]
fn installer_verifies_multi_file_digests_and_rejects_mismatch() {
    const OK_BODY: &[u8] = b"valid-sidecar-bytes";
    const BAD_BODY: &[u8] = b"tampered-runtime-bytes";

    // Matching case: both files verify and manifest is written.
    let ok_dir = tempfile::tempdir().unwrap();
    let ok_manifest = PluginManifest {
        id: "bg-verify".to_owned(),
        version: "0.1.0".to_owned(),
        name: "Verify".to_owned(),
        description: String::new(),
        license: "MIT".to_owned(),
        homepage: String::new(),
        platform: "windows-x86_64".to_owned(),
        entrypoint: "bin/a.exe".to_owned(),
        runtime_lib: Some("runtime/r.dll".to_owned()),
        capabilities: PluginCapabilities::default(),
        files: vec![
            PluginFile {
                path: "bin/a.exe".to_owned(),
                url: serve_file_once(OK_BODY),
                bytes: OK_BODY.len() as u64,
                sha256: sha256_hex(OK_BODY),
                kind: PluginFileKind::Binary,
                required: true,
                description: String::new(),
            },
            PluginFile {
                path: "runtime/r.dll".to_owned(),
                url: serve_file_once(BAD_BODY),
                bytes: BAD_BODY.len() as u64,
                sha256: sha256_hex(BAD_BODY),
                kind: PluginFileKind::Runtime,
                required: true,
                description: String::new(),
            },
        ],
    };
    plugins::install_plugin(ok_dir.path(), &ok_manifest, false, &mut |_| {}).unwrap();
    assert_eq!(
        fs::read(ok_dir.path().join("bg-verify/bin/a.exe")).unwrap(),
        OK_BODY
    );
    assert_eq!(
        fs::read(ok_dir.path().join("bg-verify/runtime/r.dll")).unwrap(),
        BAD_BODY
    );
    assert!(ok_dir.path().join("bg-verify/plugin.json").is_file());

    // Mismatch case: second file digest fails -> install rejected, .part removed, no plugin.json.
    let bad_dir = tempfile::tempdir().unwrap();
    let bad_manifest = PluginManifest {
        files: vec![
            PluginFile {
                url: serve_file_once(OK_BODY),
                ..ok_manifest.files[0].clone()
            },
            PluginFile {
                url: serve_file_once(BAD_BODY),
                sha256: sha256_hex(b"expected-different-bytes"),
                ..ok_manifest.files[1].clone()
            },
        ],
        ..ok_manifest
    };
    let err = plugins::install_plugin(bad_dir.path(), &bad_manifest, false, &mut |_| {})
        .expect_err("second file digest mismatch must fail install");
    assert!(err.to_string().contains("checksum mismatch"), "{err}");
    assert!(!bad_dir.path().join("bg-verify/runtime/r.part").exists());
    assert!(!bad_dir.path().join("bg-verify/runtime/r.dll").exists());
    assert!(!bad_dir.path().join("bg-verify/plugin.json").exists());
}
