//! Which agent CLI runs are in flight, so one of them can be stopped by its run id.
//!
//! Each run owns its own cancel flag: stopping a run never touches another one (parallel
//! conversations), and a run's entry is removed as soon as it ends, however it ends.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use archa_ai::agent::CancelToken;

#[derive(Default)]
pub(crate) struct AgentRuns {
    runs: Mutex<HashMap<String, CancelToken>>,
}

/// Registration of one run; unregisters itself on drop.
pub(crate) struct RunGuard<'a> {
    registry: &'a AgentRuns,
    run_id: String,
    token: CancelToken,
}

impl RunGuard<'_> {
    pub(crate) fn token(&self) -> &CancelToken {
        &self.token
    }
}

impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        self.registry
            .runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.run_id);
    }
}

impl AgentRuns {
    pub(crate) fn register(&self, run_id: &str) -> RunGuard<'_> {
        let token = CancelToken::new();
        self.runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(run_id.to_owned(), token.clone());
        RunGuard {
            registry: self,
            run_id: run_id.to_owned(),
            token,
        }
    }

    /// Stops one run. `false` when no such run is in flight (already finished, or never started).
    pub(crate) fn stop(&self, run_id: &str) -> bool {
        self.runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(run_id)
            .is_some_and(|t| {
                t.cancel();
                true
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_hits_only_the_named_run() {
        let runs = AgentRuns::default();
        let a = runs.register("a");
        let b = runs.register("b");
        assert!(runs.stop("a"));
        assert!(a.token().is_cancelled());
        assert!(!b.token().is_cancelled());
        assert!(!runs.stop("missing"));
    }

    #[test]
    fn a_finished_run_is_forgotten() {
        let runs = AgentRuns::default();
        drop(runs.register("a"));
        assert!(!runs.stop("a"));
    }
}
