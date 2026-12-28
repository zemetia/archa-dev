//! Run limits and cancellation for one agent CLI turn.
//!
//! The old guard was a single wall-clock deadline from spawn, so a long run that was still working
//! (tool calls streaming in) got killed exactly like a hung one. Now a run ends only when it has been
//! **silent** for `idle` (every stdout line resets the clock), when it exceeds a much looser `total`
//! cap, or when the user stops it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Default silence allowed before a run is considered hung.
pub const DEFAULT_IDLE: Duration = Duration::from_secs(300);
/// Default hard cap per run (configurable with `ARCHA_AGENT_TOTAL_TIMEOUT_SECS`).
pub const DEFAULT_TOTAL: Duration = Duration::from_secs(2 * 60 * 60);

/// Cheap, cloneable stop flag shared between the runner and whoever can stop it.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Why a run must be ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expiry {
    /// No output for the idle window.
    Idle(Duration),
    /// Ran longer than the total cap while still producing output.
    Total(Duration),
}

/// Idle + total clock. Time is passed in so the logic is testable without sleeping.
#[derive(Clone, Copy, Debug)]
pub struct Watchdog {
    idle: Option<Duration>,
    total: Option<Duration>,
    started: Instant,
    last_activity: Instant,
}

impl Watchdog {
    #[must_use]
    pub fn new(idle: Option<Duration>, total: Option<Duration>, now: Instant) -> Self {
        Self {
            idle,
            total,
            started: now,
            last_activity: now,
        }
    }

    /// Output arrived: the run is alive.
    pub fn touch(&mut self, now: Instant) {
        self.last_activity = now;
    }

    /// `Some` when the run must be ended now. The total cap wins when both are due.
    #[must_use]
    pub fn expired(&self, now: Instant) -> Option<Expiry> {
        if let Some(total) = self.total
            && now.saturating_duration_since(self.started) >= total
        {
            return Some(Expiry::Total(total));
        }
        if let Some(idle) = self.idle
            && now.saturating_duration_since(self.last_activity) >= idle
        {
            return Some(Expiry::Idle(idle));
        }
        None
    }

    /// Time until the next possible expiry, for sizing a blocking wait.
    #[must_use]
    pub fn next_check(&self, now: Instant) -> Option<Duration> {
        let idle = self
            .idle
            .map(|d| (self.last_activity + d).saturating_duration_since(now));
        let total = self
            .total
            .map(|d| (self.started + d).saturating_duration_since(now));
        match (idle, total) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
}

/// Total cap from `ARCHA_AGENT_TOTAL_TIMEOUT_SECS` (`0` = no cap), else [`DEFAULT_TOTAL`].
#[must_use]
pub fn total_from_env() -> Option<Duration> {
    match std::env::var("ARCHA_AGENT_TOTAL_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
    {
        Some(0) => None,
        Some(secs) => Some(Duration::from_secs(secs)),
        None => Some(DEFAULT_TOTAL),
    }
}

/// Human message for an expired run, naming the last thing the agent did.
#[must_use]
pub fn expiry_message(label: &str, why: Expiry, last_step: Option<&str>) -> String {
    let last = last_step.map_or_else(
        || "It never produced any output.".to_owned(),
        |s| format!("Its last step was: {s}."),
    );
    match why {
        Expiry::Idle(d) => format!(
            "{label} went silent for {}s and was stopped. {last} Try again or send a smaller request; \
             a tool call that never returns usually means the CLI itself is stuck.",
            d.as_secs()
        ),
        Expiry::Total(d) => format!(
            "{label} was stopped after running for {}s in total. {last} Raise ARCHA_AGENT_TOTAL_TIMEOUT_SECS for longer jobs.",
            d.as_secs()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;

    #[test]
    fn silent_run_expires_after_the_idle_window() {
        let t0 = Instant::now();
        let w = Watchdog::new(Some(S(10)), Some(S(100)), t0);
        assert_eq!(w.expired(t0 + S(9)), None);
        assert_eq!(w.expired(t0 + S(10)), Some(Expiry::Idle(S(10))));
    }

    #[test]
    fn output_resets_the_idle_clock_so_a_busy_run_survives_past_it() {
        let t0 = Instant::now();
        let mut w = Watchdog::new(Some(S(10)), Some(S(100)), t0);
        for step in 1..=8 {
            let now = t0 + S(step * 8);
            assert_eq!(w.expired(now), None, "step {step}");
            w.touch(now);
        }
    }

    #[test]
    fn total_cap_ends_even_a_busy_run_and_wins_over_idle() {
        let t0 = Instant::now();
        let mut w = Watchdog::new(Some(S(10)), Some(S(30)), t0);
        w.touch(t0 + S(29));
        assert_eq!(w.expired(t0 + S(31)), Some(Expiry::Total(S(30))));
    }

    #[test]
    fn no_limits_never_expire() {
        let t0 = Instant::now();
        let w = Watchdog::new(None, None, t0);
        assert_eq!(w.expired(t0 + S(1_000_000)), None);
        assert_eq!(w.next_check(t0), None);
    }

    #[test]
    fn next_check_is_the_nearest_deadline() {
        let t0 = Instant::now();
        let mut w = Watchdog::new(Some(S(10)), Some(S(30)), t0);
        assert_eq!(w.next_check(t0 + S(4)), Some(S(6)));
        w.touch(t0 + S(25));
        assert_eq!(w.next_check(t0 + S(25)), Some(S(5)));
    }

    #[test]
    fn cancel_token_is_shared_between_clones() {
        let a = CancelToken::new();
        let b = a.clone();
        assert!(!b.is_cancelled());
        a.cancel();
        assert!(b.is_cancelled());
    }

    #[test]
    fn messages_name_the_last_step() {
        let m = expiry_message("Antigravity", Expiry::Idle(S(300)), Some("call_mcp_tool"));
        assert!(m.contains("300s") && m.contains("call_mcp_tool"));
        assert!(expiry_message("X", Expiry::Idle(S(1)), None).contains("never produced"));
    }
}
