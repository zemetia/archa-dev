use std::time::Duration;

use serde_json::{Value, json};

use super::{
    Capability, HttpRequest, HttpTransport, ModelInfo, ModelPricing, Provider, ProviderMeta,
    ProviderModule, check_http_json,
};
use crate::{
    AiError, ChatRequest, DecisionRequest, DecisionResponse, GeneratedImage, ImageRequest,
    ImageResponse, LlmResponse, Message, Result, Usage,
};

pub const DEFAULT_BASE_URL: &str = "https://openrouter.ai/api/v1";
pub const DEFAULT_LLM_MODEL: &str = "anthropic/claude-sonnet-4.5";
pub const DEFAULT_IMAGE_MODEL: &str = "google/gemini-2.5-flash-image";
pub const DEFAULT_DECISION_MODEL: &str = "google/gemini-2.5-flash";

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

    fn base(&self) -> &str {
        self.base_url.trim_end_matches('/')
    }

    fn headers(api_key: &str) -> Vec<(String, String)> {
        vec![
            ("Authorization".to_owned(), format!("Bearer {api_key}")),
            ("X-Title".to_owned(), "ArchaDev".to_owned()),
        ]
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
            url: format!("{}/chat/completions", self.base()),
            headers: vec![
                ("Authorization".into(), format!("Bearer {}", self.api_key)),
                ("Content-Type".into(), "application/json".into()),
            ],
            body: json!({ "model": request.model, "messages": request.messages }),
        })
    }
}

fn output_modalities(m: &Value) -> Vec<String> {
    if let Some(arr) = m
        .pointer("/architecture/output_modalities")
        .and_then(Value::as_array)
    {
        return arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
    }
    if let Some(mod_str) = m.pointer("/architecture/modality").and_then(Value::as_str)
        && let Some((_in, out)) = mod_str.split_once("->")
    {
        return out.split('+').map(str::to_owned).collect();
    }
    vec!["text".to_owned()]
}

fn to_model_info(m: &Value) -> Option<ModelInfo> {
    let id = m.get("id")?.as_str()?.to_owned();
    let name = m
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(&id)
        .to_owned();
    let description = m
        .get("description")
        .and_then(Value::as_str)
        .map(|s| s.chars().take(400).collect());
    let context_length = m.get("context_length").and_then(Value::as_u64);
    let pricing = m.get("pricing").map(|p| ModelPricing {
        prompt: p.get("prompt").and_then(Value::as_str).map(str::to_owned),
        completion: p
            .get("completion")
            .and_then(Value::as_str)
            .map(str::to_owned),
        image: p.get("image").and_then(Value::as_str).map(str::to_owned),
    });
    Some(ModelInfo {
        id,
        name,
        description,
        context_length,
        pricing,
    })
}

fn extract_text(msg: &Value) -> String {
    match msg.get("content") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

impl ProviderModule for OpenRouter {
    fn meta(&self) -> ProviderMeta {
        ProviderMeta {
            id: "openrouter".to_owned(),
            name: "OpenRouter".to_owned(),
            capabilities: Capability::ALL.to_vec(),
            key_url: Some("https://openrouter.ai/settings/keys".to_owned()),
            key_hint: Some("sk-or-v1-…".to_owned()),
            env_keys: vec!["OPENROUTER_API_KEY".to_owned()],
        }
    }

    fn default_model(&self, capability: Capability) -> Option<&'static str> {
        match capability {
            Capability::Llm => Some(DEFAULT_LLM_MODEL),
            Capability::Image => Some(DEFAULT_IMAGE_MODEL),
            Capability::Decision => Some(DEFAULT_DECISION_MODEL),
        }
    }

    fn verify_key(
        &self,
        api_key: &str,
        transport: &dyn HttpTransport,
        timeout: Duration,
    ) -> Result<String> {
        if api_key.is_empty() {
            return Err(AiError::MissingKey("openrouter"));
        }
        let resp = transport.get(
            &format!("{}/key", self.base()),
            &Self::headers(api_key),
            timeout,
        )?;
        let json = check_http_json(&resp, "OpenRouter key")?;
        let d = json.get("data").unwrap_or(&Value::Null);
        let label = d
            .get("label")
            .and_then(Value::as_str)
            .map(|l| format!("\"{l}\" "))
            .unwrap_or_default();
        let free = if d.get("is_free_tier").and_then(Value::as_bool) == Some(true) {
            " (free tier)"
        } else {
            ""
        };
        let usage = d
            .get("usage")
            .and_then(Value::as_f64)
            .map(|u| format!(" · ${u:.2} used"))
            .unwrap_or_default();
        let left = match d.get("limit_remaining").and_then(Value::as_f64) {
            Some(rem) => format!(" · ${rem:.2} left"),
            None if d.get("limit").is_some_and(Value::is_null) => " · no limit".to_owned(),
            None => String::new(),
        };
        Ok(format!("Key {label}works{free}{usage}{left}"))
    }

    fn list_models(
        &self,
        capability: Capability,
        api_key: &str,
        transport: &dyn HttpTransport,
        timeout: Duration,
    ) -> Result<Vec<ModelInfo>> {
        let resp = transport.get(
            &format!("{}/models", self.base()),
            &Self::headers(api_key),
            timeout,
        )?;
        let json = check_http_json(&resp, "OpenRouter models")?;
        let data = json
            .get("data")
            .and_then(Value::as_array)
            .ok_or_else(|| AiError::BadResponse("OpenRouter models: no data list".to_owned()))?;
        let want = match capability {
            Capability::Llm | Capability::Decision => "text",
            Capability::Image => "image",
        };
        let models = data
            .iter()
            .filter(|m| {
                let id = m.get("id").and_then(Value::as_str).unwrap_or("");
                let outs = output_modalities(m);
                let has_want = outs.iter().any(|o| o == want);
                has_want && (capability != Capability::Image || !id.starts_with("openrouter/"))
            })
            .filter_map(to_model_info)
            .collect();
        Ok(models)
    }

    fn complete(
        &self,
        req: &ChatRequest,
        api_key: &str,
        transport: &dyn HttpTransport,
        timeout: Duration,
    ) -> Result<LlmResponse> {
        if api_key.is_empty() {
            return Err(AiError::MissingKey("openrouter"));
        }
        if req.messages.is_empty() {
            return Err(AiError::EmptyRequest);
        }
        let mut body = json!({
            "model": req.model,
            "messages": req.messages,
        });
        if let Some(t) = req.temperature {
            body["temperature"] = json!(t);
        }
        if let Some(m) = req.max_tokens {
            body["max_tokens"] = json!(m);
        }
        let resp = transport.post_json(
            &format!("{}/chat/completions", self.base()),
            &Self::headers(api_key),
            &body,
            timeout,
        )?;
        let json = check_http_json(&resp, "OpenRouter chat")?;
        if let Some(msg) = json.pointer("/error/message").and_then(Value::as_str) {
            return Err(AiError::Provider(format!("OpenRouter chat: {msg}")));
        }
        let choice = json.pointer("/choices/0/message").ok_or_else(|| {
            AiError::BadResponse("OpenRouter chat: no choices in the reply".to_owned())
        })?;
        let text = extract_text(choice);
        let model = json
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or(&req.model)
            .to_owned();
        let usage = json.get("usage").map(|u| Usage {
            input_tokens: u.get("prompt_tokens").and_then(Value::as_u64),
            output_tokens: u.get("completion_tokens").and_then(Value::as_u64),
        });
        Ok(LlmResponse { text, model, usage })
    }

    fn generate_image(
        &self,
        req: &ImageRequest,
        api_key: &str,
        transport: &dyn HttpTransport,
        timeout: Duration,
    ) -> Result<ImageResponse> {
        if api_key.is_empty() {
            return Err(AiError::MissingKey("openrouter"));
        }
        let content = if req.input_images.is_empty() {
            json!(req.prompt)
        } else {
            let mut parts = vec![json!({ "type": "text", "text": req.prompt })];
            for url in &req.input_images {
                parts.push(json!({ "type": "image_url", "image_url": { "url": url } }));
            }
            Value::Array(parts)
        };
        let mut body = json!({
            "model": req.model,
            "messages": [{ "role": "user", "content": content }],
            "modalities": ["image", "text"],
        });
        if let Some(ar) = &req.aspect_ratio {
            body["image_config"] = json!({ "aspect_ratio": ar });
        }
        let resp = transport.post_json(
            &format!("{}/chat/completions", self.base()),
            &Self::headers(api_key),
            &body,
            timeout,
        )?;
        let json = check_http_json(&resp, "OpenRouter image")?;
        if let Some(msg) = json.pointer("/error/message").and_then(Value::as_str) {
            return Err(AiError::Provider(format!("OpenRouter image: {msg}")));
        }
        let msg = json.pointer("/choices/0/message").unwrap_or(&Value::Null);
        let mut images = Vec::new();
        if let Some(arr) = msg.get("images").and_then(Value::as_array) {
            for im in arr {
                if let Some(url) = im.pointer("/image_url/url").and_then(Value::as_str)
                    && url.starts_with("data:")
                {
                    let mime = url
                        .strip_prefix("data:")
                        .and_then(|s| s.split([';', ',']).next())
                        .unwrap_or("image/png")
                        .to_owned();
                    images.push(GeneratedImage {
                        data_url: url.to_owned(),
                        mime,
                    });
                }
            }
        }
        let said = extract_text(msg).trim().to_owned();
        if images.is_empty() {
            let hint = if said.is_empty() {
                String::new()
            } else {
                let clipped: String = said.chars().take(300).collect();
                format!(" — it said: {clipped}")
            };
            return Err(AiError::BadResponse(format!(
                "OpenRouter image: {} returned no picture{hint}. Pick an image model in Settings → Model APIs.",
                req.model
            )));
        }
        let model = json
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or(&req.model)
            .to_owned();
        Ok(ImageResponse {
            images,
            model,
            text: if said.is_empty() { None } else { Some(said) },
        })
    }

    fn decide(
        &self,
        req: &DecisionRequest,
        api_key: &str,
        transport: &dyn HttpTransport,
        timeout: Duration,
    ) -> Result<DecisionResponse> {
        if req.options.is_empty() {
            return Err(AiError::BadResponse("decision has no options".to_owned()));
        }
        let opts_text = req
            .options
            .iter()
            .map(|o| match &o.description {
                Some(d) => format!("- {}: {d}", o.id),
                None => format!("- {}", o.id),
            })
            .collect::<Vec<_>>()
            .join("\n");
        let ctx_text = req
            .context
            .as_deref()
            .map(|c| format!("\nContext:\n{c}\n"))
            .unwrap_or_default();
        let prompt = format!(
            "Question: {}\n{ctx_text}\nOptions:\n{opts_text}\n\nReply ONLY with JSON: {{\"choice\":\"<option_id>\",\"reason\":\"<short reason>\",\"confidence\":0.0-1.0}}",
            req.question
        );
        let mut chat = ChatRequest::new(req.model.clone(), vec![Message::user(prompt)]);
        chat.temperature = Some(0.0);
        let llm = self.complete(&chat, api_key, transport, timeout)?;
        let raw = llm
            .text
            .trim()
            .trim_start_matches("```json")
            .trim_start_matches("```")
            .trim_end_matches("```")
            .trim();
        let parsed: Value = serde_json::from_str(raw)
            .map_err(|e| AiError::BadResponse(format!("decision JSON invalid: {e}")))?;
        let choice = parsed
            .get("choice")
            .and_then(Value::as_str)
            .ok_or_else(|| AiError::BadResponse("decision missing `choice`".to_owned()))?;
        if !req.options.iter().any(|o| o.id == choice) {
            return Err(AiError::BadResponse(format!(
                "decision returned unknown option `{choice}`"
            )));
        }
        let reason = parsed
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let confidence = parsed.get("confidence").and_then(Value::as_f64);
        Ok(DecisionResponse {
            choice: choice.to_owned(),
            reason,
            confidence,
        })
    }
}
