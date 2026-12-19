use std::sync::Arc;

use archa_api::Api;

/// Managed state: the single `archa-api` instance every command uses.
pub struct AppState {
    pub api: Arc<Api>,
}
