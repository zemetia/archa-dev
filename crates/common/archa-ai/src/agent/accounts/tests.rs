use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use tempfile::TempDir;

use super::*;

struct FakeKeyring {
    entry: Mutex<Option<Vec<u8>>>,
}

impl FakeKeyring {
    fn new(initial: Option<Vec<u8>>) -> Arc<Self> {
        Arc::new(Self {
            entry: Mutex::new(initial),
        })
    }

    fn current(&self) -> Option<Vec<u8>> {
        self.entry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl KeyringBackend for FakeKeyring {
    fn read(&self) -> Result<Option<Vec<u8>>, String> {
        Ok(self.current())
    }

    fn write(&self, blob: &[u8]) -> Result<(), String> {
        *self.entry.lock().unwrap_or_else(PoisonError::into_inner) = Some(blob.to_vec());
        Ok(())
    }

    fn delete(&self) -> Result<(), String> {
        *self.entry.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }
}

fn now_ms_i64() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

#[test]
fn parses_real_agy_login_output() {
    let raw = "\x1b[32mOpen this URL in a browser to sign in with Google:\x1b[0m\n\n  https://accounts.google.com/o/oauth2/auth?access_type=offline&client_id=123&redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback&response_type=code&state=abc\n\nPaste the authorization code (or full callback URL) and press Enter:\n";
    let url = extract_login_url(raw).expect("url should be extracted");
    assert!(url.starts_with("https://accounts.google.com/o/oauth2/auth?"));
    assert!(url.contains("state=abc"));
    assert!(needs_code_prompt(raw));
}

#[test]
fn parses_real_claude_login_output() {
    let raw = "Opening browser to sign in…\nIf the browser didn't open, visit:\nhttps://claude.ai/oauth/authorize?code=true&login_hint=user%40example.com\nPaste code here if prompted > ";
    let url = extract_login_url(raw).expect("url should be extracted");
    assert_eq!(
        url,
        "https://claude.ai/oauth/authorize?code=true&login_hint=user%40example.com"
    );
    assert!(needs_code_prompt(raw));
}

#[test]
fn ignores_unrelated_urls_and_prompts() {
    assert_eq!(extract_login_url("Visit https://example.com/docs"), None);
    assert!(!needs_code_prompt("Signed in successfully."));
}

#[test]
fn validates_email_addresses() {
    assert_eq!(
        validate_email("  user@example.com ").unwrap(),
        "user@example.com"
    );
    assert!(validate_email("").is_err());
    assert!(validate_email("not-an-email").is_err());
    assert!(validate_email("user@localhost").is_err());
    assert!(validate_email("user name@example.com").is_err());
}

#[test]
fn maps_login_errors_without_leaking_secrets() {
    assert!(friendly_login_error("Operation timed out").contains("Waktu login habis"));
    assert!(friendly_login_error("invalid_grant: code expired").contains("kedaluwarsa"));
    assert!(friendly_login_error("Error: invalid code provided").contains("tidak valid"));
    assert!(friendly_login_error("cancelled by user").contains("dibatalkan"));
    let redacted = friendly_login_error("failed with token sk-ant-secret1234567890");
    assert!(!redacted.contains("sk-ant-secret1234567890"), "{redacted}");
}

#[test]
fn reads_claude_signed_in_and_expired_states() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path();

    assert!(!claude_identity(dir, false).signed_in);
    assert!(!claude_identity(dir, false).expired);

    // Access token expired, no refresh token -> expired!
    std::fs::write(
        dir.join(".credentials.json"),
        serde_json::json!({
            "claudeAiOauth": {
                "accessToken": "old-tok",
                "expiresAt": now_ms_i64() - 60_000,
                "subscriptionType": "pro"
            }
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        dir.join(".claude.json"),
        serde_json::json!({ "oauthAccount": { "emailAddress": "expired@example.com" } })
            .to_string(),
    )
    .unwrap();
    let expired = claude_identity(dir, false);
    assert!(!expired.signed_in);
    assert!(expired.expired);
    assert_eq!(expired.email, "expired@example.com");

    // Valid refresh token -> signed in!
    std::fs::write(
        dir.join(".credentials.json"),
        serde_json::json!({
            "claudeAiOauth": {
                "refreshToken": "r-tok",
                "subscriptionType": "max"
            }
        })
        .to_string(),
    )
    .unwrap();
    let active = claude_identity(dir, false);
    assert!(active.signed_in);
    assert!(!active.expired);
    assert_eq!(active.email, "expired@example.com");
    assert_eq!(active.plan, "max");
}

#[test]
fn reads_codex_and_agy_identities() {
    let tmp = TempDir::new().unwrap();
    let claims = serde_json::json!({
        "email": "codex@example.com",
        "https://api.openai.com/auth": { "chatgpt_plan_type": "plus" }
    });
    let encoded =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(claims.to_string().as_bytes());
    let jwt = format!("h.{encoded}.s");
    std::fs::write(
        tmp.path().join("auth.json"),
        serde_json::json!({
            "tokens": { "refresh_token": "r", "id_token": jwt }
        })
        .to_string(),
    )
    .unwrap();
    let c = codex_identity(tmp.path());
    assert!(c.signed_in);
    assert_eq!(c.email, "codex@example.com");
    assert_eq!(c.plan, "plus");

    let agy_blob = serde_json::json!({
        "id_token_email": "google@example.com",
        "tier_display_name": "Google AI Ultra",
        "unified": true,
        "token": { "refresh_token": "r-agy" }
    })
    .to_string();
    let a = agy_identity(Some(agy_blob.as_bytes()));
    assert!(a.signed_in);
    assert_eq!(a.email, "google@example.com");
    assert_eq!(a.plan, "Google AI Ultra");
    assert!(!agy_identity(Some(b"not-json")).signed_in);
    assert!(!agy_identity(None).signed_in);
}

#[test]
fn parses_and_diffs_keyring_target_metadata() {
    let before = parse_target_list(
        "gemini:antigravity-unified\tantigravity-unified\t1\t2\t699\n\
         gh:github.com:user\tuser\t1\t2\t40\n",
    );
    let after = parse_target_list(
        "gemini:antigravity-unified\tantigravity-unified\t1\t2\t699\n\
         gemini:antigravity-next\tantigravity-next\t1\t2\t720\n\
         gh:github.com:user\tuser\t1\t2\t40\n",
    );
    let diff = diff_targets(&before, &after);
    assert_eq!(diff.len(), 1);
    assert_eq!(diff[0].target, "gemini:antigravity-next");
    assert_eq!(diff[0].blob_len, 720);
    assert!(is_agy_related_target("gemini:antigravity-unified"));
    assert!(is_agy_related_target("gemini:antigravity-next"));
    assert!(!is_agy_related_target("gh:github.com:user"));
}

struct MapKeyring {
    entries: Mutex<HashMap<String, (String, Vec<u8>)>>,
}

impl KeyringBackend for MapKeyring {
    fn read(&self) -> Result<Option<Vec<u8>>, String> {
        Ok(self.read_entry()?.map(|e| e.blob))
    }

    fn read_entry(&self) -> Result<Option<KeyringEntry>, String> {
        let map = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        for (svc, acc) in KNOWN_TARGETS {
            let target = format!("{svc}:{acc}");
            if let Some((user, blob)) = map.get(&target) {
                return Ok(Some(KeyringEntry {
                    target,
                    user: user.clone(),
                    blob: blob.clone(),
                }));
            }
        }
        Ok(None)
    }

    fn read_target(&self, target: &str) -> Result<Option<KeyringEntry>, String> {
        let map = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(map.get(target).map(|(user, blob)| KeyringEntry {
            target: target.to_owned(),
            user: user.clone(),
            blob: blob.clone(),
        }))
    }

    fn list_targets(&self) -> Result<Vec<KeyringTargetMeta>, String> {
        let map = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(map
            .iter()
            .map(|(target, (user, blob))| KeyringTargetMeta {
                target: target.clone(),
                user: user.clone(),
                cred_type: 1,
                persist: 2,
                blob_len: blob.len(),
            })
            .collect())
    }

    fn write(&self, blob: &[u8]) -> Result<(), String> {
        self.write_entry(&default_target_name(), ACCOUNT_UNIFIED, blob)
    }

    fn write_entry(&self, target: &str, user: &str, blob: &[u8]) -> Result<(), String> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(target.to_owned(), (user.to_owned(), blob.to_vec()));
        Ok(())
    }

    fn delete(&self) -> Result<(), String> {
        self.delete_target(&default_target_name())
    }

    fn delete_target(&self, target: &str) -> Result<(), String> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(target);
        Ok(())
    }
}

#[test]
fn agy_login_captures_diffed_target_and_restores_host_entry() {
    let tmp = TempDir::new().unwrap();
    let host_blob = serde_json::json!({
        "id_token_email": "host@example.com",
        "token": { "refresh_token": "r-host" }
    })
    .to_string()
    .into_bytes();
    let new_blob = serde_json::json!({
        "id_token_email": "new@example.com",
        "tier_display_name": "Pro",
        "token": { "refresh_token": "r-new" }
    })
    .to_string()
    .into_bytes();

    let mut initial = HashMap::new();
    initial.insert(
        "gemini:antigravity-unified".to_owned(),
        ("antigravity-unified".to_owned(), host_blob.clone()),
    );
    let kr = Arc::new(MapKeyring {
        entries: Mutex::new(initial),
    });

    // Simulate agy writing to a renamed target `gemini:antigravity-next` after code submit.
    let before = kr.list_targets().unwrap();
    let host_snap = login::HostKeyringSnapshot::Entry(kr.read_entry().unwrap().unwrap());
    let script_path = {
        let p = tmp.path().join(if cfg!(windows) {
            "fake-agy.cmd"
        } else {
            "fake-agy.sh"
        });
        #[cfg(windows)]
        std::fs::write(
            &p,
            "@echo off\r\necho https://accounts.google.com/o/oauth2/auth?state=s1\r\necho Paste the authorization code:\r\nset /p C=\r\nexit /b 0\r\n",
        )
        .unwrap();
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(
                &p,
                "#!/bin/sh\necho https://accounts.google.com/o/oauth2/auth?state=s1\necho Paste the authorization code:\nread C\nexit 0\n",
            )
            .unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        p
    };

    let profile = tmp.path().join("agy-profile");
    let session = login::LoginSession::spawn(
        AccountAgent::Agy,
        &script_path,
        &profile,
        Some("new@example.com"),
        kr.clone(),
        host_snap,
        before,
    )
    .unwrap();
    let st = session.wait_for_url();
    assert!(st.url.contains("accounts.google.com/o/oauth2/auth"));

    // Write the new credential into a renamed target BEFORE submitting code so waiter sees the diff.
    kr.write_entry("gemini:antigravity-next", "antigravity-next", &new_blob)
        .unwrap();
    let ok = session.submit_code("CODE_OK").unwrap();
    assert!(
        ok,
        "err={:?} diag={:?}",
        session.error(),
        session.diagnostic()
    );

    let saved = read_agy_profile(&profile).unwrap();
    assert_eq!(saved, new_blob);
    let meta = read_agy_target_meta(&profile).unwrap();
    assert_eq!(meta.target, "gemini:antigravity-next");

    // Host entry MUST be intact and the temporary new target cleaned up.
    let map = kr.entries.lock().unwrap();
    assert_eq!(
        map.get("gemini:antigravity-unified")
            .map(|(_, b)| b.as_slice()),
        Some(host_blob.as_slice())
    );
    assert!(!map.contains_key("gemini:antigravity-next"));
}

#[test]
fn agy_login_reports_secret_free_diagnostic_when_credential_missing() {
    let tmp = TempDir::new().unwrap();
    let kr = FakeKeyring::new(None);
    let script_path = {
        let p = tmp.path().join(if cfg!(windows) {
            "fake-agy-empty.cmd"
        } else {
            "fake-agy-empty.sh"
        });
        #[cfg(windows)]
        std::fs::write(
            &p,
            "@echo off\r\nif \"%1\"==\"login\" if \"%2\"==\"--status\" (echo Not signed in & exit /b 1)\r\necho https://accounts.google.com/o/oauth2/auth?state=s2\r\necho Paste the authorization code:\r\nset /p C=\r\nexit /b 0\r\n",
        )
        .unwrap();
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(
                &p,
                "#!/bin/sh\nif [ \"$1\" = \"login\" ] && [ \"$2\" = \"--status\" ]; then echo 'Not signed in'; exit 1; fi\necho https://accounts.google.com/o/oauth2/auth?state=s2\necho Paste the authorization code:\nread C\nexit 0\n",
            )
            .unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        p
    };

    let session = login::LoginSession::spawn(
        AccountAgent::Agy,
        &script_path,
        &tmp.path().join("agy-empty"),
        Some("miss@example.com"),
        kr,
        login::HostKeyringSnapshot::Empty,
        Vec::new(),
    )
    .unwrap();
    let _ = session.wait_for_url();
    let ok = session.submit_code("SUPER_SECRET_CODE_42").unwrap();
    assert!(!ok);
    let err = session.error().unwrap_or_default();
    let diag = session.diagnostic().unwrap_or_default();
    assert!(err.contains("gemini:antigravity-unified"), "{err}");
    assert!(diag.contains("targets_before:"), "{diag}");
    assert!(diag.contains("targets_after:"), "{diag}");
    assert!(diag.contains("env_keys_present:"), "{diag}");
    assert!(!err.contains("SUPER_SECRET_CODE_42"));
    assert!(!diag.contains("SUPER_SECRET_CODE_42"));
}

#[test]
fn manages_profiles_defaults_and_run_env_isolation() {
    let tmp = TempDir::new().unwrap();
    let kr = FakeKeyring::new(None);
    let mgr = AccountManager::with_keyring(tmp.path().to_path_buf(), kr);

    let a = mgr
        .create(&CreateAccountRequest {
            agent: AccountAgent::Claude,
            name: None,
            email: Some("work@example.com".to_owned()),
            api_key: None,
        })
        .unwrap();
    assert!(a.managed);
    assert_eq!(a.email, "work@example.com");
    assert!(PathBuf::from(&a.dir).starts_with(tmp.path()));

    // Not signed in yet -> refuses run
    assert!(mgr.run_env(AccountAgent::Claude, Some(&a.id)).is_err());

    // Simulate successful Claude login in isolated folder
    std::fs::write(
        Path::new(&a.dir).join(".credentials.json"),
        serde_json::json!({ "claudeAiOauth": { "refreshToken": "r", "subscriptionType": "pro" } })
            .to_string(),
    )
    .unwrap();
    std::fs::write(
        Path::new(&a.dir).join(".claude.json"),
        serde_json::json!({ "oauthAccount": { "emailAddress": "work@example.com" } }).to_string(),
    )
    .unwrap();

    // Default uses host login (empty env)
    assert_eq!(mgr.run_env(AccountAgent::Claude, None).unwrap().0, vec![]);

    // Setting default points runs at isolated CLAUDE_CONFIG_DIR
    mgr.update(&UpdateAccountRequest {
        id: a.id.clone(),
        name: None,
        enabled: None,
        is_default: Some(true),
    })
    .unwrap();
    let (env, label) = mgr.run_env(AccountAgent::Claude, None).unwrap();
    assert_eq!(env, vec![("CLAUDE_CONFIG_DIR".to_owned(), a.dir.clone())]);
    assert_eq!(label.as_deref(), Some("work@example.com"));

    // Explicit "host" overrides default
    assert_eq!(
        mgr.run_env(AccountAgent::Claude, Some("host")).unwrap().0,
        vec![]
    );

    // Disabling refuses runs
    mgr.update(&UpdateAccountRequest {
        id: a.id.clone(),
        name: None,
        enabled: Some(false),
        is_default: None,
    })
    .unwrap();
    assert!(mgr.run_env(AccountAgent::Claude, Some(&a.id)).is_err());

    // Deleting removes managed folder and clears default
    mgr.delete(&a.id).unwrap();
    assert!(!Path::new(&a.dir).exists());
    assert_eq!(mgr.run_env(AccountAgent::Claude, None).unwrap().0, vec![]);
}

#[test]
fn agy_use_on_host_saves_previous_login_before_switching() {
    let tmp = TempDir::new().unwrap();
    let host_blob = serde_json::json!({
        "id_token_email": "host@example.com",
        "token": { "refresh_token": "r-host" }
    })
    .to_string()
    .into_bytes();
    let second_blob = serde_json::json!({
        "id_token_email": "second@example.com",
        "token": { "refresh_token": "r-second" }
    })
    .to_string()
    .into_bytes();

    let kr = FakeKeyring::new(Some(host_blob.clone()));
    let kr_dyn: Arc<dyn KeyringBackend> = kr.clone();
    let mgr = AccountManager::with_keyring(tmp.path().to_path_buf(), kr_dyn);

    let second = mgr
        .create(&CreateAccountRequest {
            agent: AccountAgent::Agy,
            name: None,
            email: Some("second@example.com".to_owned()),
            api_key: None,
        })
        .unwrap();
    store::save_agy_profile(Path::new(&second.dir), &second_blob).unwrap();

    mgr.use_on_host(&second.id).unwrap();
    assert_eq!(kr.current().as_deref(), Some(second_blob.as_slice()));

    // Host login should have been backed up automatically!
    let overview = mgr.overview();
    assert!(
        overview
            .accounts
            .iter()
            .any(|a| a.email == "host@example.com" && a.signed_in)
    );
}

#[test]
fn login_session_parses_url_submits_code_and_cancels_cleanly() {
    let tmp = TempDir::new().unwrap();
    #[cfg(windows)]
    let script_path = {
        let p = tmp.path().join("fake-claude.cmd");
        std::fs::write(
            &p,
            "@echo off\r\n\
             echo If the browser didn't open, visit:\r\n\
             echo https://claude.ai/oauth/authorize?state=test123\r\n\
             echo Paste code here if prompted ^>\r\n\
             set /p CODE=\r\n\
             if \"%CODE%\"==\"GOOD_CODE\" (\r\n\
               echo {\"claudeAiOauth\":{\"refreshToken\":\"r-ok\",\"subscriptionType\":\"pro\"}}>\"%CLAUDE_CONFIG_DIR%\\.credentials.json\"\r\n\
               echo {\"oauthAccount\":{\"emailAddress\":\"ok@example.com\"}}>\"%CLAUDE_CONFIG_DIR%\\.claude.json\"\r\n\
               exit /b 0\r\n\
             ) else (\r\n\
               echo Error: invalid code\r\n\
               exit /b 1\r\n\
             )\r\n",
        )
        .unwrap();
        p
    };
    #[cfg(not(windows))]
    let script_path = {
        use std::os::unix::fs::PermissionsExt;
        let p = tmp.path().join("fake-claude.sh");
        std::fs::write(
            &p,
            "#!/bin/sh\n\
             echo \"If the browser didn't open, visit:\"\n\
             echo \"https://claude.ai/oauth/authorize?state=test123\"\n\
             echo \"Paste code here if prompted >\"\n\
             read CODE\n\
             if [ \"$CODE\" = \"GOOD_CODE\" ]; then\n\
               echo '{\"claudeAiOauth\":{\"refreshToken\":\"r-ok\",\"subscriptionType\":\"pro\"}}' > \"$CLAUDE_CONFIG_DIR/.credentials.json\"\n\
               echo '{\"oauthAccount\":{\"emailAddress\":\"ok@example.com\"}}' > \"$CLAUDE_CONFIG_DIR/.claude.json\"\n\
               exit 0\n\
             else\n\
               echo \"Error: invalid code\"\n\
               exit 1\n\
             fi\n",
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    };

    let mut bins = HashMap::new();
    bins.insert(AccountAgent::Claude, script_path);
    let mgr = AccountManager::with_keyring(tmp.path().join("profiles"), FakeKeyring::new(None))
        .with_bin_override(bins);

    // 1. Happy path
    let acc = mgr
        .create(&CreateAccountRequest {
            agent: AccountAgent::Claude,
            name: None,
            email: Some("ok@example.com".to_owned()),
            api_key: None,
        })
        .unwrap();
    let st = mgr.start_login(&acc.id, Some("ok@example.com")).unwrap();
    assert!(st.active);
    assert!(st.needs_code);
    assert_eq!(st.url, "https://claude.ai/oauth/authorize?state=test123");
    let finished = mgr.submit_code(&acc.id, "GOOD_CODE").unwrap();
    assert!(finished.signed_in);
    assert_eq!(finished.email, "ok@example.com");

    // 2. Wrong code path (does not leak code in error message)
    let acc2 = mgr
        .create(&CreateAccountRequest {
            agent: AccountAgent::Claude,
            name: None,
            email: Some("bad@example.com".to_owned()),
            api_key: None,
        })
        .unwrap();
    let _ = mgr.start_login(&acc2.id, Some("bad@example.com")).unwrap();
    let err = mgr.submit_code(&acc2.id, "WRONG_SECRET_999").unwrap_err();
    assert!(err.contains("tidak valid"), "{err}");
    assert!(!err.contains("WRONG_SECRET_999"), "{err}");

    // 3. Cancel path
    let acc3 = mgr
        .create(&CreateAccountRequest {
            agent: AccountAgent::Claude,
            name: None,
            email: Some("cancel@example.com".to_owned()),
            api_key: None,
        })
        .unwrap();
    let st3 = mgr
        .start_login(&acc3.id, Some("cancel@example.com"))
        .unwrap();
    assert!(st3.active);
    mgr.cancel_login(&acc3.id);
    assert!(mgr.submit_code(&acc3.id, "anything").is_err());
}
