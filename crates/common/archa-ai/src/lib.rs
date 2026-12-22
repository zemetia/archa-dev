//! Providers, OS keyring vault, and agent orchestration. Tools the agent can call live in `archa-tools`.

pub mod agent;
mod error;
mod message;
pub mod providers;
pub mod vault;

pub use error::{AiError, Result};
pub use message::{
    ChatRequest, DecisionOption, DecisionRequest, DecisionResponse, GeneratedImage, ImageRequest,
    ImageResponse, LlmResponse, Message, Role, Usage,
};
pub use vault::{KEYCHAIN_NAME, KeyringVault, MemoryVault, SecretVault, home_tag};
