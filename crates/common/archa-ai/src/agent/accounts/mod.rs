//! Account manager for isolated Claude Code, Antigravity (`agy`), and Codex login profiles.

mod identity;
mod keyring;
mod login;
mod store;
#[cfg(test)]
mod tests;
mod types;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use uuid::Uuid;

use super::AdapterId;
use super::bin_resolve::find_bin;
use super::runner::validate_bin_for_adapter;
pub use identity::{
    agy_identity, claude_host_dir, claude_identity, codex_host_dir, codex_identity,
    extract_login_url, friendly_login_error, needs_code_prompt, read_agy_profile, strip_ansi,
    validate_email,
};
pub use keyring::{ACCOUNT_UNIFIED, KeyringBackend, KeyringEntry, OsKeyring, default_target_name};
#[cfg(test)]
use keyring::{
    KNOWN_TARGETS, KeyringTargetMeta, diff_targets, is_agy_related_target, parse_target_list,
};
use login::{HostKeyringSnapshot, LoginSession};
pub use store::{
    ensure_private_dir, load_store, profile_dir, profiles_dir, read_agy_target_meta,
    save_agy_profile, save_agy_target_meta, save_store,
};
pub use types::{
    AccountAgent, AccountsOverview, AgentAccount, AgentCli, CreateAccountRequest, HostLogin,
    Identity, LoginState, StoreFile, StoredAccount, UpdateAccountRequest,
};

struct CachedHostAgy {
    at: Instant,
    blob: Option<Vec<u8>>,
    error: Option<String>,
}

/// Manages saved agent CLI profiles and active in-app login sessions.
pub struct AccountManager {
    root: PathBuf,
    keyring: Arc<dyn KeyringBackend>,
    store: Mutex<StoreFile>,
    logins: Mutex<HashMap<String, Arc<LoginSession>>>,
    agy_host_cache: Mutex<Option<CachedHostAgy>>,
    bin_override: Option<HashMap<AccountAgent, PathBuf>>,
}

impl AccountManager {
    /// Opens the account store at `<profiles_root>` using the OS keyring.
    #[must_use]
    pub fn open(profiles_root: PathBuf) -> Self {
        Self::with_keyring(profiles_root, Arc::new(OsKeyring))
    }

    /// Opens the account store at the default location for `data_dir`.
    #[must_use]
    pub fn open_default(data_dir: Option<&Path>) -> Self {
        Self::open(profiles_dir(data_dir))
    }

    /// Opens the account store with a custom keyring backend (for tests).
    #[must_use]
    pub fn with_keyring(profiles_root: PathBuf, keyring: Arc<dyn KeyringBackend>) -> Self {
        let store = load_store(&profiles_root);
        Self {
            root: profiles_root,
            keyring,
            store: Mutex::new(store),
            logins: Mutex::new(HashMap::new()),
            agy_host_cache: Mutex::new(None),
            bin_override: None,
        }
    }

    /// Overrides CLI binary paths (for tests using a fake CLI).
    #[must_use]
    pub fn with_bin_override(mut self, bins: HashMap<AccountAgent, PathBuf>) -> Self {
        self.bin_override = Some(bins);
        self
    }

    /// Root folder where managed account profiles live.
    #[must_use]
    pub fn profiles_dir(&self) -> &Path {
        &self.root
    }

    fn resolve_cli_bin(&self, agent: AccountAgent) -> Option<PathBuf> {
        if let Some(map) = &self.bin_override {
            return map.get(&agent).cloned();
        }
        find_bin(agent.bin_name())
    }

    fn identity_of(a: &StoredAccount) -> Identity {
        let dir = Path::new(&a.dir);
        match a.agent {
            AccountAgent::Claude => claude_identity(dir, false),
            AccountAgent::Codex => codex_identity(dir),
            AccountAgent::Agy => agy_identity(read_agy_profile(dir).as_deref()),
        }
    }

    fn display_name(a: &StoredAccount, ident: &Identity) -> String {
        if !ident.email.is_empty() {
            return ident.email.clone();
        }
        if !a.name.is_empty() {
            return a.name.clone();
        }
        if !a.email_hint.is_empty() {
            return a.email_hint.clone();
        }
        if ident.plan == "API key" {
            return "OpenAI API key".to_owned();
        }
        format!("{} account", a.agent.label())
    }

    fn login_state(&self, account_id: &str) -> Option<LoginState> {
        let logins = self.logins.lock().unwrap_or_else(PoisonError::into_inner);
        logins.get(account_id).map(|s| s.state())
    }

    fn dto(&self, store: &StoreFile, a: &StoredAccount) -> AgentAccount {
        let ident = Self::identity_of(a);
        let email = if ident.email.is_empty() {
            a.email_hint.clone()
        } else {
            ident.email.clone()
        };
        AgentAccount {
            id: a.id.clone(),
            agent: a.agent,
            name: Self::display_name(a, &ident),
            email,
            plan: ident.plan,
            signed_in: ident.signed_in,
            expired: ident.expired,
            enabled: a.enabled,
            is_default: store.defaults.get(&a.agent).map(String::as_str) == Some(a.id.as_str()),
            managed: a.managed,
            dir: a.dir.clone(),
            created_at: a.created_at,
            login: self.login_state(&a.id),
        }
    }

    fn agy_host_entry(&self, fresh: bool) -> (Option<KeyringEntry>, Option<String>) {
        if !fresh {
            let cache = self
                .agy_host_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(c) = &*cache
                && c.at.elapsed() < Duration::from_secs(10)
            {
                return (
                    c.blob.clone().map(|blob| KeyringEntry {
                        target: default_target_name(),
                        user: ACCOUNT_UNIFIED.to_owned(),
                        blob,
                    }),
                    c.error.clone(),
                );
            }
        }
        let (entry, error) = match self.keyring.read_entry() {
            Ok(e) => (e, None),
            Err(e) => (None, Some(e)),
        };
        let mut cache = self
            .agy_host_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *cache = Some(CachedHostAgy {
            at: Instant::now(),
            blob: entry.as_ref().map(|e| e.blob.clone()),
            error: error.clone(),
        });
        (entry, error)
    }

    fn agy_host_blob(&self, fresh: bool) -> (Option<Vec<u8>>, Option<String>) {
        let (entry, err) = self.agy_host_entry(fresh);
        (entry.map(|e| e.blob), err)
    }

    fn saved_id_for_email(store: &StoreFile, agent: AccountAgent, email: &str) -> Option<String> {
        if email.is_empty() {
            return None;
        }
        store
            .accounts
            .iter()
            .find(|a| a.agent == agent && Self::identity_of(a).email.eq_ignore_ascii_case(email))
            .map(|a| a.id.clone())
    }

    fn host_login(&self, store: &StoreFile, agent: AccountAgent) -> HostLogin {
        let (ident, error) = match agent {
            AccountAgent::Claude => (claude_identity(&claude_host_dir(), true), None),
            AccountAgent::Codex => (codex_identity(&codex_host_dir()), None),
            AccountAgent::Agy => {
                let (blob, err) = self.agy_host_blob(false);
                (agy_identity(blob.as_deref()), err)
            }
        };
        let saved_account_id = Self::saved_id_for_email(store, agent, &ident.email);
        HostLogin {
            email: ident.email,
            plan: ident.plan,
            signed_in: ident.signed_in,
            expired: ident.expired,
            saved_account_id,
            error,
        }
    }

    /// Returns CLI detection, host login status, and all saved accounts.
    #[must_use]
    pub fn overview(&self) -> AccountsOverview {
        let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        let clis = AccountAgent::ALL
            .into_iter()
            .map(|agent| {
                let bin = self.resolve_cli_bin(agent).map(|p| p.display().to_string());
                AgentCli {
                    id: agent,
                    label: agent.label().to_owned(),
                    bin,
                    version: None,
                    error: None,
                    host: self.host_login(&store, agent),
                }
            })
            .collect();
        let accounts = store.accounts.iter().map(|a| self.dto(&store, a)).collect();
        AccountsOverview {
            clis,
            accounts,
            profiles_dir: self.root.display().to_string(),
        }
    }

    /// Creates a new isolated profile folder and persists the account record.
    ///
    /// # Errors
    /// Returns a readable reason when validation or disk write fails.
    pub fn create(&self, req: &CreateAccountRequest) -> Result<AgentAccount, String> {
        let email_hint = match req.email.as_deref() {
            Some(e) if !e.trim().is_empty() => validate_email(e)?,
            _ => String::new(),
        };
        if req.api_key.as_deref().is_some_and(|k| !k.trim().is_empty())
            && req.agent != AccountAgent::Codex
        {
            return Err("API key hanya didukung untuk Codex.".to_owned());
        }
        let id = Uuid::new_v4().to_string();
        let dir = profile_dir(&self.root, req.agent, &id);
        ensure_private_dir(&dir)?;
        if let Some(key) = req
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
        {
            let body = serde_json::json!({ "OPENAI_API_KEY": key });
            let bytes = serde_json::to_vec_pretty(&body)
                .map_err(|e| format!("failed to serialize API key: {e}"))?;
            store::write_private_atomic(&dir.join("auth.json"), &bytes)?;
        }
        let name = req
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(|| email_hint.clone(), str::to_owned);
        let account = StoredAccount {
            id,
            agent: req.agent,
            name,
            email_hint,
            dir: dir.display().to_string(),
            managed: true,
            enabled: true,
            created_at: now_ms(),
        };
        let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        store.accounts.push(account.clone());
        save_store(&self.root, &store)?;
        Ok(self.dto(&store, &account))
    }

    /// Updates account name, enabled flag, or default status.
    ///
    /// # Errors
    /// Returns a readable reason when the account is missing or saving fails.
    pub fn update(&self, req: &UpdateAccountRequest) -> Result<AgentAccount, String> {
        let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        let idx = store
            .accounts
            .iter()
            .position(|a| a.id == req.id)
            .ok_or_else(|| "Akun tidak ditemukan.".to_owned())?;
        if let Some(name) = req.name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            name.clone_into(&mut store.accounts[idx].name);
        }
        if let Some(enabled) = req.enabled {
            store.accounts[idx].enabled = enabled;
        }
        let agent = store.accounts[idx].agent;
        if let Some(is_default) = req.is_default {
            if is_default {
                store.defaults.insert(agent, req.id.clone());
            } else if store.defaults.get(&agent).map(String::as_str) == Some(req.id.as_str()) {
                store.defaults.remove(&agent);
            }
        }
        save_store(&self.root, &store)?;
        let cloned = store.accounts[idx].clone();
        Ok(self.dto(&store, &cloned))
    }

    /// Deletes a saved account (cancelling any active login) and removes managed folders.
    ///
    /// # Errors
    /// Returns a readable reason when the account is missing or saving fails.
    pub fn delete(&self, account_id: &str) -> Result<(), String> {
        self.cancel_login(account_id);
        let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        let idx = store
            .accounts
            .iter()
            .position(|a| a.id == account_id)
            .ok_or_else(|| "Akun tidak ditemukan.".to_owned())?;
        let removed = store.accounts.remove(idx);
        if store.defaults.get(&removed.agent).map(String::as_str) == Some(account_id) {
            store.defaults.remove(&removed.agent);
        }
        save_store(&self.root, &store)?;
        if removed.managed {
            let dir = Path::new(&removed.dir);
            if dir.starts_with(&self.root) {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
        Ok(())
    }

    /// Saves the computer's current `agy` keyring login as a profile.
    ///
    /// # Errors
    /// Returns a readable reason if `agy` is not signed in or keyring cannot be read.
    pub fn capture_host_agy(&self) -> Result<AgentAccount, String> {
        let (entry_opt, err) = self.agy_host_entry(true);
        if let Some(e) = err {
            return Err(format!("Tidak bisa membaca login agy: {e}"));
        }
        let entry = entry_opt.ok_or_else(|| "agy belum login di komputer ini.".to_owned())?;
        let ident = agy_identity(Some(&entry.blob));
        if !ident.signed_in {
            return Err("agy belum login di komputer ini.".to_owned());
        }
        if ident.email.is_empty() {
            return Err("Login agy tidak memiliki alamat email.".to_owned());
        }
        let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        let existing_idx = store.accounts.iter().position(|a| {
            a.agent == AccountAgent::Agy
                && Self::identity_of(a)
                    .email
                    .eq_ignore_ascii_case(&ident.email)
        });
        let account = if let Some(idx) = existing_idx {
            store.accounts[idx].clone()
        } else {
            let id = Uuid::new_v4().to_string();
            let dir = profile_dir(&self.root, AccountAgent::Agy, &id);
            ensure_private_dir(&dir)?;
            let a = StoredAccount {
                id,
                agent: AccountAgent::Agy,
                name: ident.email.clone(),
                email_hint: ident.email,
                dir: dir.display().to_string(),
                managed: true,
                enabled: true,
                created_at: now_ms(),
            };
            store.accounts.push(a.clone());
            save_store(&self.root, &store)?;
            a
        };
        save_agy_profile(Path::new(&account.dir), &entry.blob)?;
        let _ = save_agy_target_meta(Path::new(&account.dir), &entry.target, &entry.user);
        Ok(self.dto(&store, &account))
    }

    /// Switches this computer's `agy` keyring login to a saved profile (saving the previous one first).
    ///
    /// # Errors
    /// Returns a readable reason if the profile is missing, not signed in, or keyring write fails.
    pub fn use_on_host(&self, account_id: &str) -> Result<(), String> {
        let a = {
            let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
            store
                .accounts
                .iter()
                .find(|x| x.id == account_id)
                .cloned()
                .ok_or_else(|| "Akun tidak ditemukan.".to_owned())?
        };
        if a.agent != AccountAgent::Agy {
            return Err("Hanya akun Antigravity yang dapat diganti di komputer ini.".to_owned());
        }
        let blob = read_agy_profile(Path::new(&a.dir))
            .ok_or_else(|| "Akun Antigravity ini belum memiliki login tersimpan.".to_owned())?;
        if !agy_identity(Some(&blob)).signed_in {
            return Err("Akun Antigravity ini belum memiliki login tersimpan.".to_owned());
        }
        // Best-effort backup of current host login before replacing it.
        if let (Some(current), None) = self.agy_host_blob(true)
            && !agy_identity(Some(&current)).email.is_empty()
        {
            let _ = self.capture_host_agy();
        }
        if let Some(meta) = read_agy_target_meta(Path::new(&a.dir)) {
            self.keyring.write_entry(&meta.target, &meta.user, &blob)?;
        } else {
            self.keyring.write(&blob)?;
        }
        *self
            .agy_host_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }

    /// Starts an isolated in-app OAuth login session for an account and waits briefly for the URL.
    ///
    /// # Errors
    /// Returns a readable Indonesian message if the account or CLI is missing or spawn fails.
    pub fn start_login(
        &self,
        account_id: &str,
        email_override: Option<&str>,
    ) -> Result<LoginState, String> {
        let (account, email_hint) = {
            let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
            let idx = store
                .accounts
                .iter()
                .position(|x| x.id == account_id)
                .ok_or_else(|| "Akun tidak ditemukan.".to_owned())?;
            if let Some(raw) = email_override.map(str::trim).filter(|s| !s.is_empty()) {
                let valid = validate_email(raw)?;
                store.accounts[idx].email_hint.clone_from(&valid);
                if store.accounts[idx].name.is_empty() {
                    store.accounts[idx].name = valid;
                }
                save_store(&self.root, &store)?;
            }
            let a = store.accounts[idx].clone();
            let hint = if a.email_hint.is_empty() {
                None
            } else {
                Some(a.email_hint.clone())
            };
            (a, hint)
        };

        let bin = self.resolve_cli_bin(account.agent).ok_or_else(|| {
            format!(
                "CLI {} tidak ditemukan di PATH. Pasang CLI terlebih dahulu.",
                account.agent.label()
            )
        })?;
        // Security check: only check real adapter bins when not using test overrides.
        if self.bin_override.is_none() {
            let adapter = match account.agent {
                AccountAgent::Claude => AdapterId::Claude,
                AccountAgent::Agy => AdapterId::Agy,
                AccountAgent::Codex => AdapterId::Codex,
            };
            validate_bin_for_adapter(adapter, &bin).map_err(|e| e.to_string())?;
        }

        // Cancel any existing login for this account (and any other agy/codex login since they share keyring/port).
        self.cancel_login(account_id);
        if matches!(account.agent, AccountAgent::Agy | AccountAgent::Codex) {
            let others: Vec<String> = {
                let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
                let logins = self.logins.lock().unwrap_or_else(PoisonError::into_inner);
                logins
                    .keys()
                    .filter(|id| {
                        store
                            .accounts
                            .iter()
                            .any(|a| a.id == **id && a.agent == account.agent)
                    })
                    .cloned()
                    .collect()
            };
            for other in others {
                self.cancel_login(&other);
            }
        }

        // Snapshot current host keyring for `agy` so completion/cancel/error restores it cleanly.
        let (host_snapshot, before_targets) = if account.agent == AccountAgent::Agy {
            let snap = match self.agy_host_entry(true) {
                (Some(entry), None) => HostKeyringSnapshot::Entry(entry),
                (None, None) => HostKeyringSnapshot::Empty,
                (_, Some(_)) => HostKeyringSnapshot::Skip,
            };
            let before = self.keyring.list_targets().unwrap_or_default();
            (snap, before)
        } else {
            (HostKeyringSnapshot::Skip, Vec::new())
        };

        let session = Arc::new(LoginSession::spawn(
            account.agent,
            &bin,
            Path::new(&account.dir),
            email_hint.as_deref(),
            Arc::clone(&self.keyring),
            host_snapshot,
            before_targets,
        )?);
        self.logins
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(account_id.to_owned(), Arc::clone(&session));
        Ok(session.wait_for_url())
    }

    /// Sends a pasted verification/authorization code to the running login session.
    ///
    /// # Errors
    /// Returns a readable Indonesian message if no login is active, the code is invalid, or login fails.
    pub fn submit_code(&self, account_id: &str, code: &str) -> Result<AgentAccount, String> {
        let session = {
            let logins = self.logins.lock().unwrap_or_else(PoisonError::into_inner);
            logins.get(account_id).cloned().ok_or_else(|| {
                "Tidak ada sesi login aktif untuk akun ini. Silakan mulai ulang.".to_owned()
            })?
        };
        let exit_ok = session.submit_code(code)?;
        let err_msg = session.error();
        let diag = session.diagnostic();
        if session.is_done() {
            self.logins
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(account_id);
        }
        let dto = {
            let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
            let a = store
                .accounts
                .iter()
                .find(|x| x.id == account_id)
                .ok_or_else(|| "Akun tidak ditemukan.".to_owned())?;
            self.dto(&store, a)
        };
        if !exit_ok || !dto.signed_in {
            let base = err_msg.unwrap_or_else(|| {
                "Login belum berhasil. Periksa kembali kode verifikasi Anda lalu coba lagi."
                    .to_owned()
            });
            if let Some(d) = diag {
                return Err(format!("{base}\n\n--- LAPORAN DIAGNOSA ---\n{d}"));
            }
            return Err(base);
        }
        Ok(dto)
    }

    /// Cancels an active login session and kills its CLI process tree.
    pub fn cancel_login(&self, account_id: &str) {
        let session = self
            .logins
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(account_id);
        if let Some(s) = session {
            s.cancel();
        }
    }

    /// Resolves environment variables to run `agent` using `account_id` (or agent default / host login).
    ///
    /// # Errors
    /// Returns a readable reason when the selected account does not exist, is disabled, or is signed out.
    pub fn run_env(
        &self,
        agent: AccountAgent,
        account_id: Option<&str>,
    ) -> Result<AccountRunEnv, String> {
        let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        let chosen = match account_id.map(str::trim) {
            Some("host") => None,
            Some(id) if !id.is_empty() => Some(id),
            _ => store.defaults.get(&agent).map(String::as_str),
        };
        let Some(chosen_id) = chosen else {
            return Ok((Vec::new(), None));
        };
        let a = store
            .accounts
            .iter()
            .find(|x| x.id == chosen_id && x.agent == agent)
            .ok_or_else(|| "Akun yang dipilih tidak ditemukan.".to_owned())?;
        let ident = Self::identity_of(a);
        let label = Self::display_name(a, &ident);
        if !a.enabled {
            return Err(format!(
                "Akun \"{label}\" sedang dinonaktifkan di Settings."
            ));
        }
        if !ident.signed_in {
            return Err(format!(
                "Akun \"{label}\" belum login atau kedaluwarsa — silakan Login ulang dari Settings → AI agents."
            ));
        }
        match agent {
            AccountAgent::Claude => Ok((
                vec![("CLAUDE_CONFIG_DIR".to_owned(), a.dir.clone())],
                Some(label),
            )),
            AccountAgent::Codex => {
                Ok((vec![("CODEX_HOME".to_owned(), a.dir.clone())], Some(label)))
            }
            AccountAgent::Agy => {
                // agy reads from the OS keyring; if a saved profile is chosen explicitly we don't silently
                // overwrite the host keyring mid-chat without user confirmation.
                Err(
                    "Akun Antigravity memakai tombol \"Gunakan akun ini\" di Settings → AI agents."
                        .to_owned(),
                )
            }
        }
    }

    /// Stops all active login sessions (called on shutdown).
    pub fn shutdown(&self) {
        let all: Vec<Arc<LoginSession>> = self
            .logins
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain()
            .map(|(_, s)| s)
            .collect();
        for s in all {
            s.cancel();
        }
    }
}

impl Drop for AccountManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Environment overrides and display label resolved for an agent CLI run.
pub type AccountRunEnv = (Vec<(String, String)>, Option<String>);

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}
