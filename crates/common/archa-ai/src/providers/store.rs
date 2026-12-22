//! Model API settings & call store (matching Electron `packages/agents/src/providers/store.ts`).
//! Non-secret selections live in `<data_dir>/providers.json`; API keys live exclusively in `SecretVault`.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::{Capability, HttpTransport, ModelInfo, ProviderRegistry, UreqTransport};
use crate::vault::{KeyringVault, MemoryVault, SecretVault};
use crate::{
    AiError, ChatRequest, DecisionRequest, DecisionResponse, ImageRequest, ImageResponse,
    LlmResponse, Result,
};

const MODELS_TTL: Duration = Duration::from_secs(10 * 60);
const VERIFY_TIMEOUT: Duration = Duration::from_secs(15);
const MODELS_TIMEOUT: Duration = Duration::from_secs(20);
const LLM_TIMEOUT: Duration = Duration::from_secs(120);
const IMAGE_TIMEOUT: Duration = Duration::from_secs(180);
const DECISION_TIMEOUT: Duration = Duration::from_secs(30);

fn vault_name(provider: &str) -> String {
    format!("provider:{provider}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeySource {
    Vault,
    Env,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilitySetting {
    pub provider: Option<String>,
    pub model: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilitySettings {
    pub llm: CapabilitySetting,
    pub image: CapabilitySetting,
    pub decision: CapabilitySetting,
}

impl CapabilitySettings {
    fn get(&self, cap: Capability) -> &CapabilitySetting {
        match cap {
            Capability::Llm => &self.llm,
            Capability::Image => &self.image,
            Capability::Decision => &self.decision,
        }
    }

    fn get_mut(&mut self, cap: Capability) -> &mut CapabilitySetting {
        match cap {
            Capability::Llm => &mut self.llm,
            Capability::Image => &mut self.image,
            Capability::Decision => &mut self.decision,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoreFile {
    version: u32,
    settings: CapabilitySettings,
}

impl Default for StoreFile {
    fn default() -> Self {
        Self {
            version: 1,
            settings: CapabilitySettings::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub id: String,
    pub name: String,
    pub capabilities: Vec<Capability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_hint: Option<String>,
    pub env_keys: Vec<String>,
    pub has_key: bool,
    pub key_source: Option<KeySource>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvidersOverview {
    pub providers: Vec<ProviderStatus>,
    pub settings: CapabilitySettings,
    pub vault: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTestResult {
    pub ok: bool,
    pub message: String,
    pub latency_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModelsResult {
    pub models: Vec<ModelInfo>,
    pub cached: bool,
}

struct CachedCatalog {
    at: Instant,
    models: Vec<ModelInfo>,
}

pub struct ProviderStore {
    registry: ProviderRegistry,
    vault: Arc<dyn SecretVault>,
    transport: Arc<dyn HttpTransport>,
    file: Option<PathBuf>,
    key_cache: Mutex<HashMap<String, Option<String>>>,
    catalog_cache: Mutex<HashMap<(String, Capability), CachedCatalog>>,
}

impl ProviderStore {
    #[must_use]
    pub fn open(data_dir: Option<&std::path::Path>) -> Self {
        let vault: Arc<dyn SecretVault> = match data_dir {
            Some(dir) => Arc::new(KeyringVault::for_data_dir(Some(dir))),
            None => Arc::new(MemoryVault::new()),
        };
        Self {
            registry: ProviderRegistry::with_builtins(),
            vault,
            transport: Arc::new(UreqTransport),
            file: data_dir.map(|d| d.join("providers.json")),
            key_cache: Mutex::new(HashMap::new()),
            catalog_cache: Mutex::new(HashMap::new()),
        }
    }

    #[must_use]
    pub fn with_deps(
        registry: ProviderRegistry,
        vault: Arc<dyn SecretVault>,
        transport: Arc<dyn HttpTransport>,
        file: Option<PathBuf>,
    ) -> Self {
        Self {
            registry,
            vault,
            transport,
            file,
            key_cache: Mutex::new(HashMap::new()),
            catalog_cache: Mutex::new(HashMap::new()),
        }
    }

    #[must_use]
    pub fn in_memory() -> Self {
        Self::with_deps(
            ProviderRegistry::with_builtins(),
            Arc::new(MemoryVault::new()),
            Arc::new(UreqTransport),
            None,
        )
    }

    pub fn overview(&self) -> ProvidersOverview {
        let providers = self
            .registry
            .list()
            .into_iter()
            .map(|m| {
                let source = self.resolve_key(&m.id).1;
                ProviderStatus {
                    id: m.id,
                    name: m.name,
                    capabilities: m.capabilities,
                    key_url: m.key_url,
                    key_hint: m.key_hint,
                    env_keys: m.env_keys,
                    has_key: source.is_some(),
                    key_source: source,
                }
            })
            .collect();
        ProvidersOverview {
            providers,
            settings: self.load_settings().settings,
            vault: self.vault.name().to_owned(),
        }
    }

    pub fn set_key(&self, provider: &str, key: Option<&str>) -> Result<ProvidersOverview> {
        self.require_module(provider)?;
        let target = vault_name(provider);
        let cleaned = key.map(str::trim).filter(|k| !k.is_empty());
        match cleaned {
            None => self.vault.delete(&target)?,
            Some(k) => self.vault.set(&target, k)?,
        }
        self.key_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(provider.to_owned(), cleaned.map(str::to_owned));
        Ok(self.overview())
    }

    pub fn select(
        &self,
        capability: Capability,
        provider: Option<&str>,
        model: Option<&str>,
    ) -> Result<ProvidersOverview> {
        let mut st = self.load_settings();
        match provider {
            None => *st.settings.get_mut(capability) = CapabilitySetting::default(),
            Some(pid) => {
                let module = self.require_module(pid)?;
                let meta = module.meta();
                if !meta.capabilities.contains(&capability) {
                    return Err(AiError::Unsupported(format!(
                        "{} has no {}",
                        meta.name,
                        capability.label()
                    )));
                }
                let chosen_model = model
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .or_else(|| module.default_model(capability).map(str::to_owned));
                *st.settings.get_mut(capability) = CapabilitySetting {
                    provider: Some(pid.to_owned()),
                    model: chosen_model,
                };
            }
        }
        self.save_settings(&st)?;
        Ok(self.overview())
    }

    pub fn models(
        &self,
        provider: &str,
        capability: Capability,
        refresh: bool,
    ) -> Result<ProviderModelsResult> {
        let module = self.require_module(provider)?;
        let key = (provider.to_owned(), capability);
        if !refresh {
            let cache = self
                .catalog_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(entry) = cache.get(&key)
                && entry.at.elapsed() < MODELS_TTL
            {
                return Ok(ProviderModelsResult {
                    models: entry.models.clone(),
                    cached: true,
                });
            }
        }
        let api_key = self.resolve_key(provider).0.unwrap_or_default();
        let models = module.list_models(
            capability,
            &api_key,
            self.transport.as_ref(),
            MODELS_TIMEOUT,
        )?;
        self.catalog_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                key,
                CachedCatalog {
                    at: Instant::now(),
                    models: models.clone(),
                },
            );
        Ok(ProviderModelsResult {
            models,
            cached: false,
        })
    }

    pub fn test(
        &self,
        provider: &str,
        key_override: Option<&str>,
        capability: Option<Capability>,
        model: Option<&str>,
    ) -> ProviderTestResult {
        let started = Instant::now();
        let done = |ok: bool, message: String, models: Option<usize>| ProviderTestResult {
            ok,
            message,
            latency_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            models,
        };
        let Ok(module) = self.require_module(provider) else {
            return done(false, format!("Unknown provider \"{provider}\""), None);
        };
        let meta = module.meta();
        let key = key_override
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(str::to_owned)
            .or_else(|| self.resolve_key(provider).0);
        let Some(api_key) = key else {
            return done(
                false,
                format!("No {} key yet — paste one first.", meta.name),
                None,
            );
        };
        let message = match module.verify_key(&api_key, self.transport.as_ref(), VERIFY_TIMEOUT) {
            Ok(msg) => msg,
            Err(e) => return done(false, e.to_string(), None),
        };
        if let (Some(cap), Some(model_id)) = (capability, model) {
            match self.models(provider, cap, false) {
                Ok(res) => {
                    let count = res.models.len();
                    if !res.models.iter().any(|m| m.id == model_id) {
                        return done(
                            false,
                            format!(
                                "{message}, but {model_id} is not a {} model on {}.",
                                cap.label(),
                                meta.name
                            ),
                            Some(count),
                        );
                    }
                    return done(
                        true,
                        format!("{message} · {model_id} is available"),
                        Some(count),
                    );
                }
                Err(e) => return done(false, e.to_string(), None),
            }
        }
        done(true, message, None)
    }

    pub fn complete(&self, req: &ChatRequest) -> Result<LlmResponse> {
        let model_override = if req.model.trim().is_empty() {
            None
        } else {
            Some(req.model.as_str())
        };
        let (provider_id, model, api_key) = self.resolve(Capability::Llm, model_override)?;
        let module = self.require_module(&provider_id)?;
        let mut resolved = req.clone();
        resolved.model = model;
        module.complete(&resolved, &api_key, self.transport.as_ref(), LLM_TIMEOUT)
    }

    pub fn generate_image(&self, req: &ImageRequest) -> Result<ImageResponse> {
        let model_override = if req.model.trim().is_empty() {
            None
        } else {
            Some(req.model.as_str())
        };
        let (provider_id, model, api_key) = self.resolve(Capability::Image, model_override)?;
        let module = self.require_module(&provider_id)?;
        let mut resolved = req.clone();
        resolved.model = model;
        module.generate_image(&resolved, &api_key, self.transport.as_ref(), IMAGE_TIMEOUT)
    }

    pub fn decide(&self, req: &DecisionRequest) -> Result<DecisionResponse> {
        let model_override = if req.model.trim().is_empty() {
            None
        } else {
            Some(req.model.as_str())
        };
        let (provider_id, model, api_key) = self.resolve(Capability::Decision, model_override)?;
        let module = self.require_module(&provider_id)?;
        let mut resolved = req.clone();
        resolved.model = model;
        module.decide(
            &resolved,
            &api_key,
            self.transport.as_ref(),
            DECISION_TIMEOUT,
        )
    }

    fn require_module(&self, id: &str) -> Result<&dyn super::ProviderModule> {
        self.registry.get(id).ok_or_else(|| {
            let known: Vec<_> = self.registry.list().into_iter().map(|m| m.id).collect();
            AiError::Unsupported(format!(
                "Unknown provider \"{id}\" (known: {})",
                known.join(", ")
            ))
        })
    }

    fn resolve_key(&self, provider: &str) -> (Option<String>, Option<KeySource>) {
        let cached = {
            let mut cache = self
                .key_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(hit) = cache.get(provider) {
                hit.clone()
            } else {
                let loaded = self.vault.get(&vault_name(provider)).ok().flatten();
                cache.insert(provider.to_owned(), loaded.clone());
                loaded
            }
        };
        if let Some(k) = cached.filter(|s| !s.is_empty()) {
            return (Some(k), Some(KeySource::Vault));
        }
        if let Some(module) = self.registry.get(provider) {
            for env_key in module.meta().env_keys {
                if let Ok(val) = std::env::var(&env_key) {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        return (Some(trimmed.to_owned()), Some(KeySource::Env));
                    }
                }
            }
        }
        (None, None)
    }

    fn resolve(
        &self,
        cap: Capability,
        model_override: Option<&str>,
    ) -> Result<(String, String, String)> {
        let st = self.load_settings();
        let slot = st.settings.get(cap);
        let Some(provider_id) = slot.provider.clone() else {
            return Err(AiError::NotConfigured(format!(
                "No {} is set up — open Settings → Model APIs and choose a provider and model.",
                cap.label()
            )));
        };
        let module = self.require_module(&provider_id)?;
        let meta = module.meta();
        if !meta.capabilities.contains(&cap) {
            return Err(AiError::Unsupported(format!(
                "{} has no {}",
                meta.name,
                cap.label()
            )));
        }
        let model = model_override
            .map(str::to_owned)
            .or_else(|| slot.model.clone())
            .or_else(|| module.default_model(cap).map(str::to_owned))
            .ok_or_else(|| {
                AiError::NotConfigured(format!(
                    "No {} model chosen — pick one in Settings → Model APIs.",
                    cap.label()
                ))
            })?;
        let Some(key) = self.resolve_key(&provider_id).0 else {
            let env_hint = if meta.env_keys.is_empty() {
                String::new()
            } else {
                format!(" or set {}", meta.env_keys.join(" / "))
            };
            return Err(AiError::NotConfigured(format!(
                "No {} API key — add it in Settings → Model APIs{env_hint}.",
                meta.name
            )));
        };
        Ok((provider_id, model, key))
    }

    fn load_settings(&self) -> StoreFile {
        let Some(path) = &self.file else {
            return StoreFile::default();
        };
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<StoreFile>(&s).ok())
            .unwrap_or_default()
    }

    fn save_settings(&self, st: &StoreFile) -> Result<()> {
        let Some(path) = &self.file else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| AiError::Store(e.to_string()))?;
        }
        let tmp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(st).map_err(|e| AiError::Store(e.to_string()))?;
        fs::write(&tmp, bytes).map_err(|e| AiError::Store(e.to_string()))?;
        fs::rename(&tmp, path).map_err(|e| AiError::Store(e.to_string()))?;
        Ok(())
    }
}
