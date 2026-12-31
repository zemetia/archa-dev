//! Identity readers, ANSI stripping, OAuth login URL extraction, and friendly error mapping.
//! Tokens and verification codes are NEVER returned or logged.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use serde_json::Value;

use super::types::Identity;

pub(crate) const AGY_CREDENTIAL_FILE: &str = "agy-credential.json";

/// Strips ANSI escape sequences (`ESC [ ... @-~`) from CLI terminal output.
#[must_use]
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for n in chars.by_ref() {
                if ('@'..='~').contains(&n) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Extracts the first OAuth login URL printed by `claude`, `agy`, or `codex`.
#[must_use]
pub fn extract_login_url(raw: &str) -> Option<String> {
    let clean = strip_ansi(raw);
    for token in clean.split_whitespace() {
        let trimmed = token.trim_matches(|c: char| {
            matches!(
                c,
                '"' | '\'' | '(' | ')' | '<' | '>' | ',' | ';' | '[' | ']'
            )
        });
        if !trimmed.starts_with("https://") {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("/oauth/authorize")
            || lower.contains("/o/oauth2/auth")
            || lower.contains("/oauth2/auth")
            || lower.contains("accounts.google.com/o/oauth")
        {
            return Some(trimmed.to_owned());
        }
    }
    None
}

/// Detects whether the CLI output is asking the user to paste an authorization code.
#[must_use]
pub fn needs_code_prompt(raw: &str) -> bool {
    let lower = strip_ansi(raw).to_ascii_lowercase();
    lower.contains("paste code")
        || lower.contains("paste the authorization code")
        || lower.contains("enter authorization code")
        || lower.contains("verification code")
        || lower.contains("full callback url")
}

/// Maps raw CLI failure text into a clear, actionable Indonesian message without leaking codes/tokens.
#[must_use]
pub fn friendly_login_error(raw: &str) -> String {
    let clean = crate::agent::redact::redact(&strip_ansi(raw));
    let lower = clean.to_ascii_lowercase();
    if lower.contains("timed out") || lower.contains("timeout") {
        return "Waktu login habis. Silakan mulai ulang login untuk mendapatkan link baru."
            .to_owned();
    }
    if lower.contains("expired") || lower.contains("invalid_grant") {
        return "Link atau kode login sudah kedaluwarsa. Silakan mulai ulang untuk mendapatkan link baru.".to_owned();
    }
    if lower.contains("invalid code")
        || lower.contains("invalid_code")
        || lower.contains("bad code")
        || lower.contains("malformed")
        || lower.contains("wrong code")
        || lower.contains("invalid authorization")
    {
        return "Kode verifikasi tidak valid atau salah. Pastikan Anda menyalin seluruh kode lalu coba lagi.".to_owned();
    }
    if lower.contains("cancelled") || lower.contains("canceled") || lower.contains("killed") {
        return "Login dibatalkan.".to_owned();
    }
    if lower.contains("access_denied") {
        return "Akses login ditolak di browser. Silakan coba lagi dan izinkan akses.".to_owned();
    }
    if lower.contains("not found") && lower.contains("cli") {
        return clean;
    }
    let last = clean
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("Proses login berhenti sebelum selesai.");
    format!("Login gagal: {last}")
}

/// Validates a user-entered email address lightly before starting login.
///
/// # Errors
/// Returns an Indonesian message if empty or missing `@` / domain dot.
pub fn validate_email(email: &str) -> Result<String, String> {
    let trimmed = email.trim();
    if trimmed.is_empty() {
        return Err("Masukkan alamat email terlebih dahulu.".to_owned());
    }
    let Some((local, domain)) = trimmed.split_once('@') else {
        return Err("Format email tidak valid (harus mengandung @).".to_owned());
    };
    if local.is_empty()
        || domain.is_empty()
        || !domain.contains('.')
        || trimmed.contains(char::is_whitespace)
    {
        return Err("Format email tidak valid. Contoh: nama@email.com".to_owned());
    }
    Ok(trimmed.to_owned())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn read_json(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn str_field(val: Option<&Value>, key: &str) -> String {
    val.and_then(|v| v.get(key))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_owned()
}

/// Default Claude host config folder (`~/.claude`).
#[must_use]
pub fn claude_host_dir() -> PathBuf {
    home_dir().join(".claude")
}

/// Default Codex host config folder (`~/.codex`).
#[must_use]
pub fn codex_host_dir() -> PathBuf {
    home_dir().join(".codex")
}

pub(crate) fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
}

/// Reads which account a Claude config folder is signed in to. Tokens are checked for presence only.
#[must_use]
pub fn claude_identity(dir: &Path, is_host: bool) -> Identity {
    let creds = read_json(&dir.join(".credentials.json"));
    let oauth = creds.as_ref().and_then(|v| v.get("claudeAiOauth"));
    let has_refresh = !str_field(oauth, "refreshToken").is_empty();
    let has_access = !str_field(oauth, "accessToken").is_empty();
    let expires_at = oauth
        .and_then(|v| v.get("expiresAt"))
        .and_then(Value::as_i64);
    let access_expired = expires_at.is_some_and(|ts| ts > 0 && ts < now_ms());
    let signed_in = has_refresh || (has_access && !access_expired);
    let expired = !signed_in && has_access && access_expired;

    let mut records = vec![dir.join(".claude.json")];
    if is_host && let Some(parent) = dir.parent() {
        records.insert(0, parent.join(".claude.json"));
    }
    let email = records
        .iter()
        .filter_map(|p| read_json(p))
        .map(|v| str_field(v.get("oauthAccount"), "emailAddress"))
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let plan = if signed_in {
        str_field(oauth, "subscriptionType")
    } else {
        String::new()
    };
    Identity {
        email,
        plan,
        signed_in,
        expired,
    }
}

/// Reads Codex `auth.json` identity (ChatGPT OAuth tokens or API key).
#[must_use]
pub fn codex_identity(dir: &Path) -> Identity {
    let Some(auth) = read_json(&dir.join("auth.json")) else {
        return Identity::default();
    };
    let tokens = auth.get("tokens");
    if !str_field(tokens, "refresh_token").is_empty() {
        let claims = jwt_claims(&str_field(tokens, "id_token"));
        let email = str_field(claims.as_ref(), "email");
        let plan = str_field(
            claims
                .as_ref()
                .and_then(|c| c.get("https://api.openai.com/auth")),
            "chatgpt_plan_type",
        );
        return Identity {
            email,
            plan,
            signed_in: true,
            expired: false,
        };
    }
    if !str_field(Some(&auth), "OPENAI_API_KEY").is_empty() {
        return Identity {
            email: String::new(),
            plan: "API key".to_owned(),
            signed_in: true,
            expired: false,
        };
    }
    Identity::default()
}

/// Reads an Antigravity (`agy`) keyring JSON blob without exposing tokens.
#[must_use]
pub fn agy_identity(blob: Option<&[u8]>) -> Identity {
    let Some(bytes) = blob else {
        return Identity::default();
    };
    let Ok(val) = serde_json::from_slice::<Value>(bytes) else {
        return Identity::default();
    };
    let has_refresh = !str_field(val.get("token"), "refresh_token").is_empty();
    let email = str_field(Some(&val), "id_token_email");
    let plan = if has_refresh {
        str_field(Some(&val), "tier_display_name")
    } else {
        String::new()
    };
    Identity {
        email,
        plan,
        signed_in: has_refresh,
        expired: false,
    }
}

fn jwt_claims(token: &str) -> Option<Value> {
    let part = token.split('.').nth(1)?;
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(part)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(part))
        .ok()?;
    serde_json::from_slice(&decoded).ok()
}

/// Reads a saved `agy` profile blob from disk.
#[must_use]
pub fn read_agy_profile(dir: &Path) -> Option<Vec<u8>> {
    std::fs::read(dir.join(AGY_CREDENTIAL_FILE)).ok()
}
