use serde_json::Value;

use crate::{ChatRequest, Result};

pub mod openrouter;

/// A transport-agnostic HTTP request, so this crate stays free of an HTTP client.
#[derive(Clone, Debug, PartialEq)]
pub struct HttpRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

pub trait Provider {
    fn id(&self) -> &'static str;

    fn build_request(&self, request: &ChatRequest) -> Result<HttpRequest>;
}
