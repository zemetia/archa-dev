//! Account profile and in-app OAuth login methods on [`Api`].

use archa_ai::AiError;
use archa_ai::agent::{
    AccountsOverview, AgentAccount, CreateAccountRequest, LoginState, UpdateAccountRequest,
};

use crate::{Api, ApiError, Result};

fn map_err(msg: String) -> ApiError {
    ApiError::Ai(AiError::Agent(msg))
}

impl Api {
    /// Returns agent CLI detection, host login states, and saved isolated accounts.
    #[must_use]
    pub fn accounts_overview(&self) -> AccountsOverview {
        self.accounts.overview()
    }

    /// Creates a new isolated account profile folder.
    pub fn accounts_create(&self, req: &CreateAccountRequest) -> Result<AgentAccount> {
        self.accounts.create(req).map_err(map_err)
    }

    /// Updates account name, enabled flag, or default status.
    pub fn accounts_update(&self, req: &UpdateAccountRequest) -> Result<AgentAccount> {
        self.accounts.update(req).map_err(map_err)
    }

    /// Deletes a saved account (cancelling any active login) and removes managed folders.
    pub fn accounts_delete(&self, id: &str) -> Result<()> {
        self.accounts.delete(id).map_err(map_err)
    }

    /// Saves the computer's current `agy` keyring login as a profile.
    pub fn accounts_capture_host_agy(&self) -> Result<AgentAccount> {
        self.accounts.capture_host_agy().map_err(map_err)
    }

    /// Switches this computer's `agy` keyring login to a saved profile (saving the previous one first).
    pub fn accounts_use_on_host(&self, id: &str) -> Result<()> {
        self.accounts.use_on_host(id).map_err(map_err)
    }

    /// Starts an isolated in-app OAuth login session and waits briefly for the login URL.
    pub fn accounts_login_start(&self, id: &str, email: Option<&str>) -> Result<LoginState> {
        self.accounts.start_login(id, email).map_err(map_err)
    }

    /// Sends a pasted verification/authorization code to the running login session.
    pub fn accounts_login_code(&self, id: &str, code: &str) -> Result<AgentAccount> {
        self.accounts.submit_code(id, code).map_err(map_err)
    }

    /// Cancels an active login session and kills its CLI process tree.
    pub fn accounts_login_cancel(&self, id: &str) {
        self.accounts.cancel_login(id);
    }
}
