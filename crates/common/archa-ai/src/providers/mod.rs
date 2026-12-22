use std::collections::HashMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    AiError, ChatRequest, DecisionRequest, DecisionResponse, ImageRequest, ImageResponse,
    LlmResponse, Result,
};

pub mod openrouter;
pub mod store;

/// Capabilities a Model API provider can serve (matches Electron `Capability`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Capability {
    Llm,
    Image,
    Decision,
}

impl Capability {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Llm => "Text model (LLM)",
            Self::Image => "Image model",
            Self::Decision => "Decision model",
        }
    }

    pub const ALL: [Self; 3] = [Self::Llm, Self::Image, Self::Decision];
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelPricing {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_length: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pricing: Option<ModelPricing>,
}

/// Static metadata describing a provider aggregator/vendor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderMeta {
    pub id: String,
    pub name: String,
    pub capabilities: Vec<Capability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_hint: Option<String>,
    pub env_keys: Vec<String>,
}

/// A transport-agnostic HTTP request, so this crate can be tested offline without network IO.
#[derive(Clone, Debug, PartialEq)]
pub struct HttpRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

/// A transport-agnostic HTTP response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

/// Injectable HTTP transport (production uses [`UreqTransport`]; tests inject a mock).
pub trait HttpTransport: Send + Sync {
    fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        timeout: Duration,
    ) -> Result<HttpResponse>;
    fn post_json(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &Value,
        timeout: Duration,
    ) -> Result<HttpResponse>;
}

/// Production HTTP transport backed by `ureq`.
#[derive(Clone, Copy, Debug, Default)]
pub struct UreqTransport;

impl HttpTransport for UreqTransport {
    fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        timeout: Duration,
    ) -> Result<HttpResponse> {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .build();
        let agent: ureq::Agent = config.into();
        let mut req = agent.get(url);
        for (k, v) in headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let mut resp = req.call().map_err(map_ureq_err)?;
        let status = resp.status().as_u16();
        let body = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| AiError::BadResponse(e.to_string()))?;
        Ok(HttpResponse { status, body })
    }

    fn post_json(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &Value,
        timeout: Duration,
    ) -> Result<HttpResponse> {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .build();
        let agent: ureq::Agent = config.into();
        let mut req = agent.post(url);
        for (k, v) in headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let payload =
            serde_json::to_string(body).map_err(|e| AiError::BadResponse(e.to_string()))?;
        let mut resp = req
            .header("Content-Type", "application/json")
            .send(payload)
            .map_err(map_ureq_err)?;
        let status = resp.status().as_u16();
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| AiError::BadResponse(e.to_string()))?;
        Ok(HttpResponse { status, body: text })
    }
}

fn map_ureq_err(err: ureq::Error) -> AiError {
    match err {
        ureq::Error::Timeout(_) => AiError::Timeout(err.to_string()),
        other => AiError::Network(other.to_string()),
    }
}

/// Maps HTTP status codes to structured `AiError` matching Electron's `providers/http.ts`.
pub fn check_http_json(resp: &HttpResponse, label: &str) -> Result<Value> {
    if resp.status == 401 || resp.status == 403 {
        return Err(AiError::Auth(format!("{label}: HTTP {}", resp.status)));
    }
    if resp.status == 402 {
        return Err(AiError::Credits(format!("{label}: HTTP 402")));
    }
    if resp.status == 429 {
        return Err(AiError::RateLimit(format!("{label}: HTTP 429")));
    }
    if resp.status >= 400 {
        let msg = serde_json::from_str::<Value>(&resp.body)
            .ok()
            .and_then(|v| {
                v.get("error")
                    .and_then(|e| e.get("message"))
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| format!("HTTP {}", resp.status));
        return Err(AiError::Provider(format!("{label}: {msg}")));
    }
    serde_json::from_str(&resp.body)
        .map_err(|e| AiError::BadResponse(format!("{label}: invalid JSON: {e}")))
}

/// Legacy single-request builder trait (preserved for compatibility).
pub trait Provider {
    fn id(&self) -> &'static str;

    fn build_request(&self, request: &ChatRequest) -> Result<HttpRequest>;
}

/// Full Model API provider module matching Electron `ProviderModule`.
pub trait ProviderModule: Send + Sync {
    fn meta(&self) -> ProviderMeta;

    fn default_model(&self, capability: Capability) -> Option<&'static str>;

    fn verify_key(
        &self,
        api_key: &str,
        transport: &dyn HttpTransport,
        timeout: Duration,
    ) -> Result<String>;

    fn list_models(
        &self,
        capability: Capability,
        api_key: &str,
        transport: &dyn HttpTransport,
        timeout: Duration,
    ) -> Result<Vec<ModelInfo>>;

    fn complete(
        &self,
        req: &ChatRequest,
        api_key: &str,
        transport: &dyn HttpTransport,
        timeout: Duration,
    ) -> Result<LlmResponse>;

    fn generate_image(
        &self,
        req: &ImageRequest,
        api_key: &str,
        transport: &dyn HttpTransport,
        timeout: Duration,
    ) -> Result<ImageResponse>;

    fn decide(
        &self,
        req: &DecisionRequest,
        api_key: &str,
        transport: &dyn HttpTransport,
        timeout: Duration,
    ) -> Result<DecisionResponse>;
}

/// Registry of available Model API providers.
#[derive(Default)]
pub struct ProviderRegistry {
    providers: HashMap<String, Box<dyn ProviderModule>>,
    order: Vec<String>,
}

impl ProviderRegistry {
    #[must_use]
    pub fn with_builtins() -> Self {
        let mut r = Self::default();
        r.register(Box::new(openrouter::OpenRouter::new("")));
        r
    }

    pub fn register(&mut self, module: Box<dyn ProviderModule>) {
        let id = module.meta().id;
        if !self.providers.contains_key(&id) {
            self.order.push(id.clone());
        }
        self.providers.insert(id, module);
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&dyn ProviderModule> {
        self.providers.get(id).map(Box::as_ref)
    }

    #[must_use]
    pub fn list(&self) -> Vec<ProviderMeta> {
        self.order
            .iter()
            .filter_map(|id| self.providers.get(id).map(|m| m.meta()))
            .collect()
    }
}
