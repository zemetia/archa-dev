//! TTL cache with a validity key: an entry is reused only while it is fresh *and* its key still
//! equals the caller's (so an updated binary or catalog file invalidates it). Loads are
//! serialized, so concurrent callers share one load.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};

struct Entry<K, V> {
    key: K,
    at: Instant,
    ttl: Duration,
    value: V,
}

pub struct CatalogCache<I, K> {
    // Behind a `Mutex<Option<..>>` so the cache can be a `static`.
    map: Mutex<Option<HashMap<I, Entry<K, super::ModelCatalog>>>>,
    // One lock per id, so a slow load of one agent never holds up another.
    load_locks: Mutex<Option<HashMap<I, Arc<Mutex<()>>>>>,
}

/// What the cache holds for an id and a validity key.
pub enum Lookup {
    Fresh(super::ModelCatalog),
    /// Same key, but past its TTL: usable now, worth refreshing.
    Stale(super::ModelCatalog),
    Miss,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<I: Hash + Eq + Copy, K: PartialEq + Clone> CatalogCache<I, K> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            map: Mutex::new(None),
            load_locks: Mutex::new(None),
        }
    }

    fn fresh(&self, id: I, key: &K) -> Option<super::ModelCatalog> {
        let guard = lock(&self.map);
        let e = guard.as_ref()?.get(&id)?;
        (e.key == *key && e.at.elapsed() < e.ttl).then(|| e.value.clone())
    }

    fn lock_for(&self, id: I) -> Arc<Mutex<()>> {
        let mut g = lock(&self.load_locks);
        Arc::clone(g.get_or_insert_with(HashMap::new).entry(id).or_default())
    }

    fn store(&self, id: I, key: &K, value: &super::ModelCatalog, ttl: Duration) {
        lock(&self.map).get_or_insert_with(HashMap::new).insert(
            id,
            Entry {
                key: key.clone(),
                at: Instant::now(),
                ttl,
                value: value.clone(),
            },
        );
    }

    /// Cached value regardless of age, as long as `key` still matches.
    pub fn lookup(&self, id: I, key: &K) -> Lookup {
        let guard = lock(&self.map);
        match guard.as_ref().and_then(|m| m.get(&id)) {
            Some(e) if e.key == *key && e.at.elapsed() < e.ttl => Lookup::Fresh(e.value.clone()),
            Some(e) if e.key == *key => Lookup::Stale(e.value.clone()),
            _ => Lookup::Miss,
        }
    }

    /// Reloads `id` unless a load of it is already running (then does nothing). For background refreshes.
    pub fn refresh_unless_running(
        &self,
        id: I,
        key: &K,
        load: impl FnOnce(I) -> (super::ModelCatalog, Duration),
    ) {
        let l = self.lock_for(id);
        let _guard = match l.try_lock() {
            Ok(g) => g,
            Err(TryLockError::Poisoned(p)) => p.into_inner(),
            Err(TryLockError::WouldBlock) => return,
        };
        let (value, ttl) = load(id);
        self.store(id, key, &value, ttl);
    }

    /// The cached value for `id`, or the result of `load` (value and its TTL), stored under `key`.
    pub fn get_or_load(
        &self,
        id: I,
        key: &K,
        refresh: bool,
        load: impl FnOnce(I) -> (super::ModelCatalog, Duration),
    ) -> super::ModelCatalog {
        if !refresh && let Some(v) = self.fresh(id, key) {
            return v;
        }
        let l = self.lock_for(id);
        let _one_at_a_time = lock(&l);
        // Someone may have loaded while this caller waited.
        if !refresh && let Some(v) = self.fresh(id, key) {
            return v;
        }
        let (value, ttl) = load(id);
        self.store(id, key, &value, ttl);
        value
    }
}
