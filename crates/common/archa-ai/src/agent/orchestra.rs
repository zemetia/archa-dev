//! Orchestrate mode / worker delegation hub (matching Electron's `delegate`, `wait_workers`, `tell_worker`).
//! Workers execute on real background threads and `wait_blocking` waits on a `Condvar` until completion or timeout.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{AiError, Result};

/// Maximum concurrent workers one orchestrate lead may spawn (matching Electron `MAX_WORKERS`).
pub const MAX_WORKERS: usize = 8;

/// Default wait timeout matching Electron (`timeoutSec` default 240).
pub const DEFAULT_WAIT_TIMEOUT: Duration = Duration::from_secs(240);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkerStatus {
    Queued,
    Working,
    Done,
    Failed,
}

impl WorkerStatus {
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Done | Self::Failed)
    }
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitWorkersResult {
    pub workers: Vec<OrchestraWorker>,
    pub timed_out: bool,
}

struct HubState {
    workers: HashMap<String, OrchestraWorker>,
}

#[derive(Clone)]
pub struct OrchestraHub {
    inner: Arc<(Mutex<HubState>, Condvar)>,
}

impl Default for OrchestraHub {
    fn default() -> Self {
        Self::new()
    }
}

impl OrchestraHub {
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new((
                Mutex::new(HubState {
                    workers: HashMap::new(),
                }),
                Condvar::new(),
            )),
        }
    }

    pub fn delegate(&self, req: DelegateRequest) -> Result<OrchestraWorker> {
        let name = req.name.trim();
        let task = req.task.trim();
        if name.is_empty() || task.is_empty() {
            return Err(AiError::Agent(
                "delegate requires non-empty `name` and `task`".to_owned(),
            ));
        }
        let mut state = self.inner.0.lock().unwrap_or_else(PoisonError::into_inner);
        let active = state
            .workers
            .values()
            .filter(|w| w.parent_thread_id == req.parent_thread_id && !w.status.is_terminal())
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
        state
            .workers
            .insert(worker.thread_id.clone(), worker.clone());
        Ok(worker)
    }

    /// Registers a worker and executes `runner` on a background thread.
    /// Transitions `Queued` → `Working` → `Done`/`Failed`, draining any follow-up `tell_worker`
    /// messages queued while the worker runs, and wakes any `wait_blocking` caller.
    pub fn delegate_and_spawn<F>(&self, req: DelegateRequest, runner: F) -> Result<OrchestraWorker>
    where
        F: Fn(&str, &str) -> std::result::Result<String, String> + Send + 'static,
    {
        let worker = self.delegate(req)?;
        let worker_id = worker.thread_id.clone();
        let initial_task = worker.task.clone();
        let hub = self.clone();
        {
            let mut state = self.inner.0.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(w) = state.workers.get_mut(&worker_id) {
                w.status = WorkerStatus::Working;
            }
        }
        let started_snapshot = {
            let state = self.inner.0.lock().unwrap_or_else(PoisonError::into_inner);
            state.workers.get(&worker_id).cloned().unwrap_or(worker)
        };
        thread::spawn(move || {
            let mut next_prompt = initial_task;
            loop {
                let outcome = runner(&worker_id, &next_prompt);
                match outcome {
                    Ok(report) => match hub.drain_inbox_or_complete(&worker_id, report, false) {
                        Ok(Some(follow_ups)) => next_prompt = follow_ups.join("\n\n"),
                        Ok(None) | Err(_) => break,
                    },
                    Err(err) => {
                        let _ = hub.drain_inbox_or_complete(&worker_id, err, true);
                        break;
                    }
                }
            }
        });
        Ok(started_snapshot)
    }

    /// Atomically drains pending `tell_worker` messages OR transitions the worker to terminal
    /// status (`Done`/`Failed`) under a single lock acquisition so messages queued concurrently
    /// with completion are never lost.
    ///
    /// Returns `Ok(Some(messages))` when follow-up messages were drained (worker stays `Working`),
    /// or `Ok(None)` when the worker has been finalized (`Done`/`Failed`).
    pub fn drain_inbox_or_complete(
        &self,
        worker_ref: &str,
        report: String,
        failed: bool,
    ) -> Result<Option<Vec<String>>> {
        let target = worker_ref.trim();
        let mut state = self.inner.0.lock().unwrap_or_else(PoisonError::into_inner);
        let worker = state
            .workers
            .values_mut()
            .find(|w| w.thread_id == target || w.name.eq_ignore_ascii_case(target))
            .ok_or_else(|| AiError::Agent(format!("unknown worker \"{target}\"")))?;
        if !failed && !worker.inbox.is_empty() {
            return Ok(Some(std::mem::take(&mut worker.inbox)));
        }
        worker.status = if failed {
            WorkerStatus::Failed
        } else {
            WorkerStatus::Done
        };
        worker.report = Some(report);
        self.inner.1.notify_all();
        Ok(None)
    }

    /// Atomically drains all pending `tell_worker` messages for a worker.
    pub fn drain_inbox(&self, worker_ref: &str) -> Vec<String> {
        let target = worker_ref.trim();
        let mut state = self.inner.0.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(worker) = state
            .workers
            .values_mut()
            .find(|w| w.thread_id == target || w.name.eq_ignore_ascii_case(target))
        else {
            return Vec::new();
        };
        std::mem::take(&mut worker.inbox)
    }

    pub fn tell(&self, worker_ref: &str, message: &str) -> Result<TellWorkerResult> {
        let target = worker_ref.trim();
        let msg = message.trim();
        if msg.is_empty() {
            return Err(AiError::Agent(
                "tell_worker message cannot be empty".to_owned(),
            ));
        }
        let mut state = self.inner.0.lock().unwrap_or_else(PoisonError::into_inner);
        let worker = state
            .workers
            .values_mut()
            .find(|w| w.thread_id == target || w.name.eq_ignore_ascii_case(target))
            .ok_or_else(|| AiError::Agent(format!("unknown worker \"{target}\"")))?;
        let queued = !worker.status.is_terminal();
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
        let mut state = self.inner.0.lock().unwrap_or_else(PoisonError::into_inner);
        let worker = state
            .workers
            .values_mut()
            .find(|w| w.thread_id == target || w.name.eq_ignore_ascii_case(target))
            .ok_or_else(|| AiError::Agent(format!("unknown worker \"{target}\"")))?;
        worker.status = if failed {
            WorkerStatus::Failed
        } else {
            WorkerStatus::Done
        };
        worker.report = Some(report);
        let snapshot = worker.clone();
        self.inner.1.notify_all();
        Ok(snapshot)
    }

    pub fn list_workers(&self, parent_thread_id: Option<&str>) -> Vec<OrchestraWorker> {
        let state = self.inner.0.lock().unwrap_or_else(PoisonError::into_inner);
        state
            .workers
            .values()
            .filter(|w| parent_thread_id.is_none_or(|p| w.parent_thread_id == p))
            .cloned()
            .collect()
    }

    pub fn wait_snapshot(&self, filter: Option<&[String]>) -> Vec<OrchestraWorker> {
        let state = self.inner.0.lock().unwrap_or_else(PoisonError::into_inner);
        matching_workers(&state.workers, filter)
    }

    /// Blocks until all matching workers finish (`Done` or `Failed`) or `timeout` elapses.
    #[must_use]
    pub fn wait_blocking(&self, filter: Option<&[String]>, timeout: Duration) -> WaitWorkersResult {
        let deadline = Instant::now() + timeout;
        let (lock, cvar) = &*self.inner;
        let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            let workers = matching_workers(&state.workers, filter);
            if workers.is_empty() || workers.iter().all(|w| w.status.is_terminal()) {
                return WaitWorkersResult {
                    workers,
                    timed_out: false,
                };
            }
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return WaitWorkersResult {
                    workers,
                    timed_out: true,
                };
            };
            let (guard, timeout_res) = cvar
                .wait_timeout(state, remaining)
                .unwrap_or_else(PoisonError::into_inner);
            state = guard;
            if timeout_res.timed_out() {
                let workers = matching_workers(&state.workers, filter);
                let still_running = workers.iter().any(|w| !w.status.is_terminal());
                return WaitWorkersResult {
                    workers,
                    timed_out: still_running,
                };
            }
        }
    }
}

fn matching_workers(
    map: &HashMap<String, OrchestraWorker>,
    filter: Option<&[String]>,
) -> Vec<OrchestraWorker> {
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
