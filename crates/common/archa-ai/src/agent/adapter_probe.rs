//! Cache + single-flight for `--version` probes of agent CLIs.
//!
//! Results are keyed by `(path, mtime)` so an updated CLI is probed again. Successes live as long
//! as their key; failures expire after [`FAIL_TTL`] so a hung or logged-out CLI is retried later,
//! not on every call. Concurrent callers of the same key share one probe.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// How long a failed probe is remembered.
pub const FAIL_TTL: Duration = Duration::from_secs(60);

/// Cache key: executable path and its modification time.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProbeKey {
    path: PathBuf,
    mtime: Option<SystemTime>,
}

impl ProbeKey {
    #[must_use]
    pub fn new(path: PathBuf, mtime: Option<SystemTime>) -> Self {
        Self { path, mtime }
    }

    /// Key for the file as it is on disk right now.
    #[must_use]
    pub fn for_path(path: &Path) -> Self {
        let mtime = path.metadata().and_then(|m| m.modified()).ok();
        Self::new(path.to_path_buf(), mtime)
    }
}

type Outcome = Result<String, String>;

struct Flight {
    result: Mutex<Option<Outcome>>,
    done: Condvar,
}

enum Slot {
    InFlight(Arc<Flight>),
    Done(Outcome, Instant),
}

static CACHE: Mutex<Option<HashMap<ProbeKey, Slot>>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Cached outcome if one exists and is still valid; never blocks and never probes.
#[must_use]
pub fn cached_outcome(key: &ProbeKey) -> Option<Outcome> {
    cached_outcome_ttl(key, FAIL_TTL)
}

fn cached_outcome_ttl(key: &ProbeKey, ttl: Duration) -> Option<Outcome> {
    match lock(&CACHE).as_ref()?.get(key)? {
        Slot::Done(Ok(v), _) => Some(Ok(v.clone())),
        Slot::Done(Err(e), at) if at.elapsed() < ttl => Some(Err(e.clone())),
        _ => None,
    }
}

/// Returns the cached outcome or runs `probe` once, however many threads ask at the same time.
pub fn probe_cached_with(
    key: &ProbeKey,
    fail_ttl: Duration,
    probe: impl FnOnce() -> Outcome,
) -> Outcome {
    let flight = {
        let mut guard = lock(&CACHE);
        let map = guard.get_or_insert_with(HashMap::new);
        match map.get(key) {
            Some(Slot::Done(Ok(v), _)) => return Ok(v.clone()),
            Some(Slot::Done(Err(e), at)) if at.elapsed() < fail_ttl => return Err(e.clone()),
            Some(Slot::InFlight(f)) => {
                let f = Arc::clone(f);
                drop(guard);
                let mut res = lock(&f.result);
                while res.is_none() {
                    res = f.done.wait(res).unwrap_or_else(PoisonError::into_inner);
                }
                return res
                    .clone()
                    .unwrap_or_else(|| Err("probe vanished".to_owned()));
            }
            _ => {
                let f = Arc::new(Flight {
                    result: Mutex::new(None),
                    done: Condvar::new(),
                });
                map.insert(key.clone(), Slot::InFlight(Arc::clone(&f)));
                f
            }
        }
    };
    let outcome = catch_unwind(AssertUnwindSafe(probe))
        .unwrap_or_else(|_| Err("version probe panicked".to_owned()));
    if let Some(map) = lock(&CACHE).as_mut() {
        map.insert(key.clone(), Slot::Done(outcome.clone(), Instant::now()));
    }
    *lock(&flight.result) = Some(outcome.clone());
    flight.done.notify_all();
    outcome
}
