use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;

/// One CDP event (`Page.loadEventFired`, `Target.attachedToTarget`, ...).
#[derive(Clone, Debug, PartialEq)]
pub struct CdpEvent {
    pub method: String,
    pub params: Value,
    /// Set when the event came from an attached target session (OOPIF, worker).
    pub session_id: Option<String>,
}

/// Append-only log of the events a transport received, with a way to wait for one that arrives after a point in time.
///
/// Waiting is by `mark()` taken *before* the command that causes the event, so an event that is fast cannot be missed.
#[derive(Default)]
pub struct EventLog {
    events: Mutex<Vec<CdpEvent>>,
    arrived: Condvar,
}

impl EventLog {
    pub fn push(&self, event: CdpEvent) {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
        self.arrived.notify_all();
    }

    /// Position to pass to [`EventLog::wait_after`] / [`EventLog::since`].
    pub fn mark(&self) -> usize {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// Every event received after `mark`.
    pub fn since(&self, mark: usize) -> Vec<CdpEvent> {
        let events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        events.iter().skip(mark).cloned().collect()
    }

    /// Waits for the first event after `mark` for which `matches` is true.
    pub fn wait_after(
        &self,
        mark: usize,
        timeout: Duration,
        matches: impl Fn(&CdpEvent) -> bool,
    ) -> Option<CdpEvent> {
        let deadline = Instant::now() + timeout;
        let mut events = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let Some(found) = events.iter().skip(mark).find(|e| matches(e)) {
                return Some(found.clone());
            }
            let left = deadline.checked_duration_since(Instant::now())?;
            events = self
                .arrived
                .wait_timeout(events, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}
