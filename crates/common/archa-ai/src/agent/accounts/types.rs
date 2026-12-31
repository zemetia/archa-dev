//! Types for agent CLI accounts and in-app OAuth login sessions.

use serde::{Deserialize, Serialize};

/// Agent CLI that supports saved login profiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccountAgent {
    Claude,
    Agy,
    Codex,
}

impl AccountAgent {
    /// CLI executable name on `PATH`.
    #[must_use]
    pub const fn bin_name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Agy => "agy",
            Self::Codex => "codex",
        }
    }

    /// Display label used in the UI and errors.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Agy => "Antigravity",
            Self::Codex => "Codex",
        }
    }

    /// Folder slug under `<data_dir>/profiles/`.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Agy => "agy",
            Self::Codex => "codex",
        }
    }

    /// All supported account agents in display order.
    pub const ALL: [Self; 3] = [Self::Claude, Self::Agy, Self::Codex];
}

/// Persisted account record in `profiles/accounts.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAccount {
    pub id: String,
    pub agent: AccountAgent,
    pub name: String,
    #[serde(default)]
    pub email_hint: String,
    pub dir: String,
    pub managed: bool,
    pub enabled: bool,
    pub created_at: i64,
}

/// File format for `profiles/accounts.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreFile {
    pub version: u32,
    #[serde(default)]
    pub accounts: Vec<StoredAccount>,
    #[serde(default)]
    pub defaults: std::collections::HashMap<AccountAgent, String>,
}

impl Default for StoreFile {
    fn default() -> Self {
        Self {
            version: 1,
            accounts: Vec::new(),
            defaults: std::collections::HashMap::new(),
        }
    }
}

/// Login identity read from a config folder or keyring blob. Tokens are NEVER exposed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub email: String,
    pub plan: String,
    pub signed_in: bool,
    #[serde(default)]
    pub expired: bool,
}

/// State of the computer's own default CLI login.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostLogin {
    pub email: String,
    pub plan: String,
    pub signed_in: bool,
    #[serde(default)]
    pub expired: bool,
    pub saved_account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Installed CLI info paired with its host login state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCli {
    pub id: AccountAgent,
    pub label: String,
    pub bin: Option<String>,
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub host: HostLogin,
}

/// Live state of an in-app login session (codes and tokens are never included).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginState {
    pub active: bool,
    pub url: String,
    pub output: String,
    pub needs_code: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Secret-free diagnostic report shown when login exits 0 but credentials cannot be captured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<String>,
}

/// Account DTO returned to the UI.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)]
pub struct AgentAccount {
    pub id: String,
    pub agent: AccountAgent,
    pub name: String,
    pub email: String,
    pub plan: String,
    pub signed_in: bool,
    #[serde(default)]
    pub expired: bool,
    pub enabled: bool,
    pub is_default: bool,
    pub managed: bool,
    pub dir: String,
    pub created_at: i64,
    pub login: Option<LoginState>,
}

/// Full overview for Settings → AI agents.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountsOverview {
    pub clis: Vec<AgentCli>,
    pub accounts: Vec<AgentAccount>,
    pub profiles_dir: String,
}

/// Request to create a new saved account profile.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateAccountRequest {
    pub agent: AccountAgent,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
}

/// Request to update a saved account profile.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAccountRequest {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub is_default: Option<bool>,
}
