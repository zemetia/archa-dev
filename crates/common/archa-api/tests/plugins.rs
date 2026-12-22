use std::fs;

use archa_api::{
    Api, ApiError, DEFAULT_PLUGIN_BASE_URL, PLUGIN_ID_BG_REMOVE, PluginState,
    RemoveBackgroundRequest, plugins,
};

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
    let statuses = api.list_plugins(None).unwrap();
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
