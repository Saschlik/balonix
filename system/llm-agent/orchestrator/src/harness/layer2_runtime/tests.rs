use super::embedding::{
    cache_lookup_in, cache_store_in, embedding_read_timeout, EMBED_BATCH_READ_TIMEOUT,
    EMBED_CACHE_TTL, EMBED_REACHABILITY_TIMEOUT_MS, EMBED_SINGLE_READ_TIMEOUT,
};
use super::*;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

#[test]
fn embedding_cache_reuses_same_port_and_isolates_ports() {
    let (mut c, t0, q) = (VecDeque::new(), Instant::now(), "mache monitore 10%");
    let (d5, ttl, v) = (Duration::from_secs(5), EMBED_CACHE_TTL, vec![0.1, 0.2]);
    cache_store_in(&mut c, 8090, q.into(), v.clone(), t0, 64);
    assert_eq!(cache_lookup_in(&mut c, 8090, q, t0 + d5, ttl), Some(v));
    assert!(cache_lookup_in(&mut c, 8091, q, t0 + d5, ttl).is_none());
    assert!(cache_lookup_in(&mut c, 8090, q, t0 + ttl + d5, ttl).is_none());
}

#[test]
fn embedding_cache_evicts_oldest_beyond_capacity() {
    let (mut c, t0, ttl) = (VecDeque::new(), Instant::now(), EMBED_CACHE_TTL);
    for i in 0..70usize {
        let at = t0 + Duration::from_millis(i as u64);
        cache_store_in(&mut c, 8090, format!("q-{i}"), vec![i as f32], at, 64);
    }
    assert_eq!(c.len(), 64);
    let t1 = t0 + Duration::from_secs(1);
    assert!(cache_lookup_in(&mut c, 8090, "q-0", t1, ttl).is_none());
    let hit = cache_lookup_in(&mut c, 8090, "q-69", t1, ttl);
    assert_eq!(hit, Some(vec![69.0]));
}

#[test]
fn detached_worker_args_isolate_cgroup_and_env() {
    let bin = "/run/current-system/sw/bin/balonix-llama-server";
    let envs = [("BALONIX_LLAMA_PORT", "8090")];
    let args = ComputeRuntimeManager::build_detached_worker_args(&[bin, "start"], &envs);
    assert!(args.iter().any(|a| a == "--property=Type=forking"));
    assert!(args.iter().any(|a| a == "--property=MemoryMax=8G"));
    assert!(args.iter().any(|a| a == "--setenv=BALONIX_LLAMA_PORT=8090"));
    let sep = args.iter().position(|a| a == "--").expect("separator");
    assert_eq!(args[sep + 1], bin);
    assert_eq!(args[sep + 2], "start");
}

#[test]
fn compute_backend_uses_vulkan_and_accepts_legacy_cuda_alias() {
    assert_eq!(
        ComputeBackend::Vulkan.label(),
        "Vulkan Compute (Cross-Vendor)"
    );
    let parsed_vulkan: ComputeBackend = serde_json::from_str("\"vulkan\"").unwrap();
    let parsed_cuda: ComputeBackend = serde_json::from_str("\"cuda\"").unwrap();
    assert_eq!(parsed_vulkan, ComputeBackend::Vulkan);
    assert_eq!(parsed_cuda, ComputeBackend::Vulkan);
}

#[test]
fn embedding_wake_backoff_suppresses_repeated_start_attempts() {
    // Ein gescheiterter Weckversuch darf 30 s lang nicht erneut blockieren.
    ComputeRuntimeManager::note_embedding_wake(true);
    assert!(ComputeRuntimeManager::embedding_wake_suppressed());
    ComputeRuntimeManager::note_embedding_wake(false);
    assert!(!ComputeRuntimeManager::embedding_wake_suppressed());
}

#[test]
fn embedding_timeouts_stay_within_routing_latency_budget() {
    const { assert!(EMBED_REACHABILITY_TIMEOUT_MS <= 150) };
    assert_eq!(embedding_read_timeout(1), EMBED_SINGLE_READ_TIMEOUT);
    assert!(embedding_read_timeout(1) <= Duration::from_secs(3));
    assert_eq!(embedding_read_timeout(32), EMBED_BATCH_READ_TIMEOUT);
    assert!(embedding_read_timeout(32) <= Duration::from_secs(5));
}
