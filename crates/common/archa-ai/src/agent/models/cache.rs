//! TTL cache with a validity key: an entry is reused only while it is fresh *and* its key still
//! equals the caller's (so an updated binary or catalog file invalidates it). Loads are
//! serialized, so concurrent callers share one load.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Mutex, MutexGuard, PoisonError};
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
    load_lock: Mutex<()>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<I: Hash + Eq + Copy, K: PartialEq + Clone> CatalogCache<I, K> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            map: Mutex::new(None),
            load_lock: Mutex::new(()),
        }
    }

    fn fresh(&self, id: I, key: &K) -> Option<super::ModelCatalog> {
        let guard = lock(&self.map);
        let e = guard.as_ref()?.get(&id)?;
        (e.key == *key && e.at.elapsed() < e.ttl).then(|| e.value.clone())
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
        let _one_at_a_time = lock(&self.load_lock);
        // Someone may have loaded while this caller waited.
        if !refresh && let Some(v) = self.fresh(id, key) {
            return v;
        }
        let (value, ttl) = load(id);
        lock(&self.map).get_or_insert_with(HashMap::new).insert(
            id,
            Entry {
                key: key.clone(),
                at: Instant::now(),
                ttl,
                value: value.clone(),
            },
        );
        value
    }
}
