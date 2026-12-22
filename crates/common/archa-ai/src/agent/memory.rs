//! Persistent agent memory store matching Electron's `remember` / `forget` / `recall` MCP tools.

use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{AiError, Result};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEntry {
    pub id: String,
    pub key: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    pub updated_at: u64,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

pub struct MemoryStore {
    file: Option<PathBuf>,
    entries: Mutex<Vec<MemoryEntry>>,
}

impl MemoryStore {
    #[must_use]
    pub fn open(data_dir: Option<&std::path::Path>) -> Self {
        let file = data_dir.map(|d| d.join("memory.json"));
        let loaded = file
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<Vec<MemoryEntry>>(&s).ok())
            .unwrap_or_default();
        Self {
            file,
            entries: Mutex::new(loaded),
        }
    }

    #[must_use]
    pub fn in_memory() -> Self {
        Self {
            file: None,
            entries: Mutex::new(Vec::new()),
        }
    }

    pub fn list(&self, scope: Option<&str>) -> Vec<MemoryEntry> {
        let entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        entries
            .iter()
            .filter(|e| scope.is_none_or(|s| e.scope.as_deref() == Some(s)))
            .cloned()
            .collect()
    }

    pub fn remember(&self, key: &str, text: &str, scope: Option<&str>) -> Result<MemoryEntry> {
        let k = key.trim();
        let t = text.trim();
        if k.is_empty() || t.is_empty() {
            return Err(AiError::Store(
                "memory key and text must be non-empty".to_owned(),
            ));
        }
        let snapshot = {
            let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
            let ts = now_ms();
            let entry = if let Some(existing) = entries
                .iter_mut()
                .find(|e| e.key == k && e.scope.as_deref() == scope)
            {
                t.clone_into(&mut existing.text);
                existing.updated_at = ts;
                existing.clone()
            } else {
                let new_entry = MemoryEntry {
                    id: Uuid::new_v4().to_string(),
                    key: k.to_owned(),
                    text: t.to_owned(),
                    scope: scope.map(str::to_owned),
                    updated_at: ts,
                };
                entries.push(new_entry.clone());
                new_entry
            };
            let all = entries.clone();
            drop(entries);
            self.save(&all)?;
            entry
        };
        Ok(snapshot)
    }

    pub fn forget(&self, key_or_id: &str) -> Result<bool> {
        let target = key_or_id.trim();
        let (removed, snapshot) = {
            let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
            let before = entries.len();
            entries.retain(|e| e.id != target && e.key != target);
            (entries.len() < before, entries.clone())
        };
        if removed {
            self.save(&snapshot)?;
        }
        Ok(removed)
    }

    pub fn recall(&self, query: Option<&str>, scope: Option<&str>) -> Vec<MemoryEntry> {
        let q = query.map(|s| s.trim().to_ascii_lowercase());
        self.list(scope)
            .into_iter()
            .filter(|e| match &q {
                None => true,
                Some(term) if term.is_empty() => true,
                Some(term) => {
                    e.key.to_ascii_lowercase().contains(term)
                        || e.text.to_ascii_lowercase().contains(term)
                }
            })
            .collect()
    }

    fn save(&self, entries: &[MemoryEntry]) -> Result<()> {
        let Some(path) = &self.file else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| AiError::Store(e.to_string()))?;
        }
        let tmp = path.with_extension("json.tmp");
        let bytes =
            serde_json::to_vec_pretty(entries).map_err(|e| AiError::Store(e.to_string()))?;
        fs::write(&tmp, bytes).map_err(|e| AiError::Store(e.to_string()))?;
        fs::rename(&tmp, path).map_err(|e| AiError::Store(e.to_string()))?;
        Ok(())
    }
}
