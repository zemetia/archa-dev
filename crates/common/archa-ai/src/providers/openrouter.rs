use serde_json::json;

use super::{HttpRequest, Provider};
use crate::{AiError, ChatRequest, Result};

pub const DEFAULT_BASE_URL: &str = "https://openrouter.ai/api/v1";

pub struct OpenRouter {
    api_key: String,
    base_url: String,
}

impl OpenRouter {
    #[must_use]
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            base_url: DEFAULT_BASE_URL.to_owned(),
        }
    }

    #[must_use]
    pub fn with_base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into();
        self
    }
}

impl Provider for OpenRouter {
    fn id(&self) -> &'static str {
        "openrouter"
    }

    fn build_request(&self, request: &ChatRequest) -> Result<HttpRequest> {
        if self.api_key.is_empty() {
            return Err(AiError::MissingKey("openrouter"));
        }
        if request.messages.is_empty() {
            return Err(AiError::EmptyRequest);
        }
        Ok(HttpRequest {
            url: format!("{}/chat/completions", self.base_url.trim_end_matches('/')),
            headers: vec![
                ("Authorization".into(), format!("Bearer {}", self.api_key)),
                ("Content-Type".into(), "application/json".into()),
            ],
            body: json!({ "model": request.model, "messages": request.messages }),
        })
    }
}
