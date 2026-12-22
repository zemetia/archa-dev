//! Persistent chat history store (matching Electron `packages/agents/src/chat-store.ts`).
//! Each conversation thread is saved atomically to `<data_dir>/chats/<docId>/<threadId>.json`.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use super::events::{Phase, TaskSize};
use crate::{AiError, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatRole {
    User,
    Agent,
    Tool,
    Thinking,
    Status,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub doc_id: String,
    pub run_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    pub ts: u64,
    pub role: ChatRole,
    pub agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<Phase>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<TaskSize>,
}

impl ChatMessage {
    #[must_use]
    pub fn thread_key(&self) -> &str {
        self.thread_id.as_deref().unwrap_or(&self.run_id)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatThreadFile {
    pub version: u32,
    pub thread_id: String,
    pub agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
    pub messages: Vec<ChatMessage>,
}

fn safe_name(id: &str) -> String {
    let s: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    if s.is_empty() { "thread".to_owned() } else { s }
}

pub struct ChatStore {
    root: Option<PathBuf>,
    cache: Mutex<HashMap<String, Vec<ChatMessage>>>,
}

impl ChatStore {
    #[must_use]
    pub fn open(data_dir: Option<&std::path::Path>) -> Self {
        Self {
            root: data_dir.map(|d| d.join("chats")),
            cache: Mutex::new(HashMap::new()),
        }
    }

    #[must_use]
    pub fn in_memory() -> Self {
        Self {
            root: None,
            cache: Mutex::new(HashMap::new()),
        }
    }

    fn doc_dir(&self, doc_id: &str) -> Option<PathBuf> {
        self.root.as_ref().map(|r| r.join(safe_name(doc_id)))
    }

    pub fn list(&self, doc_id: &str) -> Vec<ChatMessage> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(msgs) = cache.get(doc_id) {
            return msgs.clone();
        }
        let mut loaded = Vec::new();
        if let Some(dir) = self.doc_dir(doc_id)
            && let Ok(entries) = fs::read_dir(&dir)
        {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("json")
                    && let Ok(raw) = fs::read_to_string(&path)
                    && let Ok(file) = serde_json::from_str::<ChatThreadFile>(&raw)
                {
                    loaded.extend(file.messages.into_iter().map(|mut m| {
                        doc_id.clone_into(&mut m.doc_id);
                        m
                    }));
                }
            }
        }
        loaded.sort_by_key(|m| m.ts);
        cache.insert(doc_id.to_owned(), loaded.clone());
        loaded
    }

    pub fn append(&self, doc_id: &str, msg: ChatMessage) -> Result<()> {
        let thread_id = msg.thread_key().to_owned();
        let thread_msgs: Vec<ChatMessage> = {
            let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            let list = cache.entry(doc_id.to_owned()).or_default();
            if let Some(existing) = list.iter_mut().find(|m| m.id == msg.id) {
                *existing = msg;
            } else {
                list.push(msg);
            }
            list.sort_by_key(|m| m.ts);
            list.iter()
                .filter(|m| m.thread_key() == thread_id)
                .cloned()
                .collect()
        };
        self.write_thread(doc_id, &thread_id, &thread_msgs)
    }

    pub fn delete_thread(&self, doc_id: &str, thread_id: &str) {
        {
            let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(list) = cache.get_mut(doc_id) {
                list.retain(|m| m.thread_key() != thread_id);
            }
        }
        if let Some(dir) = self.doc_dir(doc_id) {
            let _ = fs::remove_file(dir.join(format!("{}.json", safe_name(thread_id))));
        }
    }

    fn write_thread(&self, doc_id: &str, thread_id: &str, messages: &[ChatMessage]) -> Result<()> {
        let Some(dir) = self.doc_dir(doc_id) else {
            return Ok(());
        };
        let Some(first) = messages.first() else {
            return Ok(());
        };
        let last = messages.last().unwrap_or(first);
        fs::create_dir_all(&dir).map_err(|e| AiError::Store(e.to_string()))?;
        let file = ChatThreadFile {
            version: 1,
            thread_id: thread_id.to_owned(),
            agent: first.agent.clone(),
            persona: messages.iter().find_map(|m| m.persona.clone()),
            created_at: first.ts,
            updated_at: last.ts,
            messages: messages.to_vec(),
        };
        let path = dir.join(format!("{}.json", safe_name(thread_id)));
        let tmp = dir.join(format!("{}.json.tmp", safe_name(thread_id)));
        let bytes = serde_json::to_vec_pretty(&file).map_err(|e| AiError::Store(e.to_string()))?;
        fs::write(&tmp, bytes).map_err(|e| AiError::Store(e.to_string()))?;
        fs::rename(&tmp, path).map_err(|e| AiError::Store(e.to_string()))?;
        Ok(())
    }
}
