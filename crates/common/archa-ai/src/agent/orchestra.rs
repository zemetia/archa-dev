//! Orchestrate mode / worker delegation hub (matching Electron's `delegate`, `wait_workers`, `tell_worker`).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{AiError, Result};

/// Maximum concurrent workers one orchestrate lead may spawn (matching Electron `MAX_WORKERS`).
pub const MAX_WORKERS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkerStatus {
    Queued,
    Working,
    Done,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrchestraWorker {
    pub thread_id: String,
    pub parent_thread_id: String,
    pub name: String,
    pub task: String,
    pub status: WorkerStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inbox: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DelegateRequest {
    pub parent_thread_id: String,
    pub name: String,
    pub task: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TellWorkerResult {
    pub thread_id: String,
    pub queued: bool,
}

#[derive(Default)]
pub struct OrchestraHub {
    workers: Mutex<HashMap<String, OrchestraWorker>>,
}

impl OrchestraHub {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn delegate(&self, req: DelegateRequest) -> Result<OrchestraWorker> {
        let name = req.name.trim();
        let task = req.task.trim();
        if name.is_empty() || task.is_empty() {
            return Err(AiError::Agent(
                "delegate requires non-empty `name` and `task`".to_owned(),
            ));
        }
        let mut map = self.workers.lock().unwrap_or_else(PoisonError::into_inner);
        let active = map
            .values()
            .filter(|w| {
                w.parent_thread_id == req.parent_thread_id
                    && matches!(w.status, WorkerStatus::Queued | WorkerStatus::Working)
            })
            .count();
        if active >= MAX_WORKERS {
            return Err(AiError::Agent(format!(
                "maximum of {MAX_WORKERS} concurrent workers reached"
            )));
        }
        let worker = OrchestraWorker {
            thread_id: format!("worker-{}", Uuid::new_v4().simple()),
            parent_thread_id: req.parent_thread_id,
            name: name.to_owned(),
            task: task.to_owned(),
            status: WorkerStatus::Queued,
            report: None,
            inbox: Vec::new(),
        };
        map.insert(worker.thread_id.clone(), worker.clone());
        Ok(worker)
    }

    pub fn tell(&self, worker_ref: &str, message: &str) -> Result<TellWorkerResult> {
        let target = worker_ref.trim();
        let msg = message.trim();
        if msg.is_empty() {
            return Err(AiError::Agent(
                "tell_worker message cannot be empty".to_owned(),
            ));
        }
        let mut map = self.workers.lock().unwrap_or_else(PoisonError::into_inner);
        let worker = map
            .values_mut()
            .find(|w| w.thread_id == target || w.name.eq_ignore_ascii_case(target))
            .ok_or_else(|| AiError::Agent(format!("unknown worker \"{target}\"")))?;
        let queued = matches!(worker.status, WorkerStatus::Queued | WorkerStatus::Working);
        worker.inbox.push(msg.to_owned());
        Ok(TellWorkerResult {
            thread_id: worker.thread_id.clone(),
            queued,
        })
    }

    pub fn complete(
        &self,
        worker_ref: &str,
        report: String,
        failed: bool,
    ) -> Result<OrchestraWorker> {
        let target = worker_ref.trim();
        let mut map = self.workers.lock().unwrap_or_else(PoisonError::into_inner);
        let worker = map
            .values_mut()
            .find(|w| w.thread_id == target || w.name.eq_ignore_ascii_case(target))
            .ok_or_else(|| AiError::Agent(format!("unknown worker \"{target}\"")))?;
        worker.status = if failed {
            WorkerStatus::Failed
        } else {
            WorkerStatus::Done
        };
        worker.report = Some(report);
        Ok(worker.clone())
    }

    pub fn list_workers(&self, parent_thread_id: Option<&str>) -> Vec<OrchestraWorker> {
        let map = self.workers.lock().unwrap_or_else(PoisonError::into_inner);
        map.values()
            .filter(|w| parent_thread_id.is_none_or(|p| w.parent_thread_id == p))
            .cloned()
            .collect()
    }

    pub fn wait_snapshot(&self, filter: Option<&[String]>) -> Vec<OrchestraWorker> {
        let map = self.workers.lock().unwrap_or_else(PoisonError::into_inner);
        map.values()
            .filter(|w| match filter {
                None | Some([]) => true,
                Some(list) => list
                    .iter()
                    .any(|f| w.thread_id == *f || w.name.eq_ignore_ascii_case(f)),
            })
            .cloned()
            .collect()
    }
}
