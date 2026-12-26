//! Probe cache: single-flight, failure TTL, (path, mtime) keys, and the non-blocking listing.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use archa_ai::agent::{ProbeKey, cached_outcome, list_adapters, probe_cached_with};

fn key(name: &str, secs: u64) -> ProbeKey {
    ProbeKey::new(
        PathBuf::from(format!("/fake/{name}")),
        Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs)),
    )
}

#[test]
fn concurrent_callers_share_one_probe() {
    let k = key("single-flight", 1);
    let calls = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                let r = probe_cached_with(&k, Duration::from_secs(60), || {
                    calls.fetch_add(1, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(150));
                    Ok("1.0".to_owned())
                });
                assert_eq!(r.as_deref(), Ok("1.0"));
            });
        }
    });
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(cached_outcome(&k), Some(Ok("1.0".to_owned())));
}

#[test]
fn failures_are_cached_until_the_ttl_expires() {
    let k = key("fail-ttl", 1);
    let calls = AtomicUsize::new(0);
    let run = |ttl| {
        probe_cached_with(&k, ttl, || {
            calls.fetch_add(1, Ordering::SeqCst);
            Err("hung".to_owned())
        })
    };
    assert!(run(Duration::from_secs(60)).is_err());
    assert!(run(Duration::from_secs(60)).is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 1, "failure must be cached");
    assert!(run(Duration::ZERO).is_err());
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "expired failure is retried"
    );
}

#[test]
fn a_new_mtime_is_probed_again() {
    let calls = AtomicUsize::new(0);
    for secs in [1, 1, 2] {
        let _ = probe_cached_with(&key("mtime", secs), Duration::from_secs(60), || {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(format!("v{secs}"))
        });
    }
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn a_panicking_probe_does_not_wedge_waiters() {
    let k = key("panic", 1);
    let r = probe_cached_with(&k, Duration::from_secs(60), || panic!("boom"));
    assert!(r.unwrap_err().contains("panicked"));
}

#[test]
fn list_adapters_is_instant_and_lists_all_three() {
    let start = std::time::Instant::now();
    let list = list_adapters();
    assert!(start.elapsed() < Duration::from_secs(2));
    let ids: Vec<_> = list.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["claude", "agy", "codex"]);
    for a in &list {
        assert_eq!(a.available, a.bin.is_some());
        if let Some(b) = &a.bin {
            assert!(PathBuf::from(b).is_absolute());
        }
    }
}
