//! Layer 2: Inferenz-Runtime & Hardware-Scheduler (Rust-Ebene)
//!
//! - Out-of-Process Compute Worker isolation (never crashes the OS harness if GPU driver fails).
//! - Pragmatic Hardware Backend auto-detection: CUDA (NVIDIA) -> Vulkan (AMD/Intel/Mesa) -> CPU AVX2.
//! - Desktop-First Scheduling: Cooperative yielding & Linux `nice` priority (no aggressive task kills).
//! - Local-First with seamless Home-Server / Desktop LAN Offloading support.
//! - Finish-to-Standby Lifecycle: Jobs complete cleanly when UI closes, then return to Standby.

use crate::harness::layer1_weights::{VramGuardStatus, VramHeadroomGuard};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const EMBED_CACHE_CAPACITY: usize = 64;
const EMBED_CACHE_TTL: Duration = Duration::from_secs(300);

#[derive(Debug, Clone)]
struct CachedEmbedding {
    port: u16,
    text: String,
    vector: Vec<f32>,
    cached_at: Instant,
}

fn embedding_query_cache() -> &'static Mutex<VecDeque<CachedEmbedding>> {
    static CACHE: OnceLock<Mutex<VecDeque<CachedEmbedding>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(VecDeque::with_capacity(EMBED_CACHE_CAPACITY)))
}

fn resolve_embedding_port() -> u16 {
    std::env::var("BALONIX_EMBEDDING_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8090)
}

/// Health state of the dedicated embedding worker as seen by the orchestrator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmbeddingWorkerHealth {
    /// Worker answered with a usable embedding vector.
    Ready,
    /// No TCP listener on the configured port (standby, wrong port, worker down).
    Unreachable,
    /// Port answered, but the response could not be parsed into a vector.
    Error,
}

/// Diagnostic snapshot of the embedding model actually served on
/// `BALONIX_EMBEDDING_PORT`: model name, vector dimension and health.
/// Used by `doctor`/status output and by `tests/embedding_model_switch_tests.rs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbeddingWorkerDiagnostics {
    pub port: u16,
    pub model: Option<String>,
    pub dimensions: Option<usize>,
    pub health: EmbeddingWorkerHealth,
}

fn cache_lookup_in(
    cache: &mut VecDeque<CachedEmbedding>,
    port: u16,
    text: &str,
    now: Instant,
    ttl: Duration,
) -> Option<Vec<f32>> {
    cache.retain(|entry| now.saturating_duration_since(entry.cached_at) < ttl);
    if let Some(pos) = cache.iter().position(|e| e.port == port && e.text == text) {
        if let Some(mut entry) = cache.remove(pos) {
            entry.cached_at = now;
            let vec = entry.vector.clone();
            cache.push_back(entry);
            return Some(vec);
        }
    }
    None
}

fn cache_store_in(
    cache: &mut VecDeque<CachedEmbedding>,
    port: u16,
    text: String,
    vector: Vec<f32>,
    now: Instant,
    capacity: usize,
) {
    if text.is_empty() || vector.is_empty() || capacity == 0 {
        return;
    }
    cache.retain(|e| !(e.port == port && e.text == text));
    while cache.len() >= capacity {
        cache.pop_front();
    }
    cache.push_back(CachedEmbedding {
        port,
        text,
        vector,
        cached_at: now,
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ComputeBackend {
    #[serde(alias = "cuda")]
    Vulkan,
    CpuAvx2,
}

impl ComputeBackend {
    pub fn label(&self) -> &'static str {
        match self {
            ComputeBackend::Vulkan => "Vulkan Compute (Cross-Vendor)",
            ComputeBackend::CpuAvx2 => {
                if cfg!(target_arch = "aarch64") {
                    "CPU ARM64 NEON Fallback"
                } else {
                    "CPU AVX2 Fallback"
                }
            }
        }
    }

    /// Universal hardware detection: Vulkan compute across x86_64/ARM64 GPUs, otherwise CPU fallback.
    pub fn detect_best() -> Self {
        if Path::new("/dev/dri/renderD128").exists() || Path::new("/dev/nvidiactl").exists() {
            return ComputeBackend::Vulkan;
        }
        ComputeBackend::CpuAvx2
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum ComputeEndpoint {
    /// Standard: Out-of-process worker on local machine (Shared Memory `/dev/shm` + localhost worker)
    LocalOnDevice {
        shm_path: String,
        host: String,
        port: u16,
    },
    /// Optional: Offload heavy Tier 2/3 models to user's own Home-Server or Desktop PC on LAN
    HomeServerOffload {
        server_host: String,
        server_port: u16,
        fallback_local: bool,
    },
}

impl Default for ComputeEndpoint {
    fn default() -> Self {
        ComputeEndpoint::LocalOnDevice {
            shm_path: "/dev/shm/balonix-compute-shm".to_string(),
            host: "127.0.0.1".to_string(),
            port: 8089,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeTelemetry {
    pub backend: ComputeBackend,
    pub backend_label: String,
    pub endpoint: ComputeEndpoint,
    pub worker_isolated: bool,
    pub standby_mode_active: bool,
    pub vram_guard: VramGuardStatus,
}

pub struct ComputeRuntimeManager {
    pub backend: ComputeBackend,
    pub endpoint: ComputeEndpoint,
}

impl ComputeRuntimeManager {
    pub fn new(endpoint: ComputeEndpoint) -> Self {
        Self {
            backend: ComputeBackend::detect_best(),
            endpoint,
        }
    }

    pub fn telemetry(&self) -> RuntimeTelemetry {
        let vram = VramHeadroomGuard::probe();
        RuntimeTelemetry {
            backend: self.backend,
            backend_label: self.backend.label().to_string(),
            endpoint: self.endpoint.clone(),
            worker_isolated: true,
            standby_mode_active: true,
            vram_guard: vram,
        }
    }

    /// Resolve active (host, port) for the out-of-process compute worker, respecting Home-Server offload.
    pub fn resolve_worker_target(&self) -> (String, u16) {
        // Notbremse für Gate-Läufe und Tests: `BALONIX_CHAT_PORT` zeigt auf einen
        // Port, an dem nichts lauscht, damit alle Modellpfade schnell und
        // deterministisch scheitern — statt auf einen halb gestorbenen Server zu
        // warten. Analog zu BALONIX_EMBEDDING_PORT.
        if let Ok(raw) = std::env::var("BALONIX_CHAT_PORT") {
            if let Ok(port) = raw.parse::<u16>() {
                return ("127.0.0.1".to_string(), port);
            }
        }
        match &self.endpoint {
            ComputeEndpoint::LocalOnDevice { host, port, .. } => {
                let effective_port = if *port == 11435 { 8089 } else { *port };
                (host.clone(), effective_port)
            }
            ComputeEndpoint::HomeServerOffload {
                server_host,
                server_port,
                fallback_local,
            } => {
                if Self::is_tcp_reachable(server_host, *server_port, 350) {
                    (server_host.clone(), *server_port)
                } else if *fallback_local {
                    ("127.0.0.1".to_string(), 8089)
                } else {
                    (server_host.clone(), *server_port)
                }
            }
        }
    }

    pub fn is_tcp_reachable(host: &str, port: u16, timeout_ms: u64) -> bool {
        let addr_str = format!("{}:{}", host, port);
        if let Ok(mut addrs) = addr_str.to_socket_addrs() {
            if let Some(addr) = addrs.next() {
                return TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms))
                    .is_ok();
            }
        }
        false
    }

    fn wait_for_tcp(
        host: &str,
        port: u16,
        attempts: usize,
        delay_ms: u64,
        timeout_ms: u64,
    ) -> bool {
        for _ in 0..attempts {
            if Self::is_tcp_reachable(host, port, timeout_ms) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
        false
    }

    /// Negative-Cache für den Embedding-Weckversuch: ein gerade gescheiterter
    /// Start wird 30 s lang nicht wiederholt, damit das Routing nie blockiert.
    fn embedding_wake_backoff() -> &'static std::sync::Mutex<Option<std::time::Instant>> {
        static BACKOFF: std::sync::OnceLock<std::sync::Mutex<Option<std::time::Instant>>> =
            std::sync::OnceLock::new();
        BACKOFF.get_or_init(|| std::sync::Mutex::new(None))
    }

    fn embedding_wake_suppressed() -> bool {
        Self::embedding_wake_backoff()
            .lock()
            .map(|guard| {
                guard
                    .map(|t| t.elapsed() < Duration::from_secs(30))
                    .unwrap_or(false)
            })
            .unwrap_or(false)
    }

    fn note_embedding_wake(failed: bool) {
        if let Ok(mut guard) = Self::embedding_wake_backoff().lock() {
            *guard = if failed {
                Some(std::time::Instant::now())
            } else {
                None
            };
        }
    }

    fn build_detached_worker_args(exec_argv: &[&str], envs: &[(&str, &str)]) -> Vec<String> {
        let mut args = vec![
            "--user".to_string(),
            "--quiet".to_string(),
            "--collect".to_string(),
            "--property=Type=forking".to_string(),
            "--property=Slice=app-graphical.slice".to_string(),
            "--property=MemoryMax=8G".to_string(),
        ];
        for (k, v) in envs {
            args.push(format!("--setenv={}={}", k, v));
        }
        args.push("--".to_string());
        args.extend(exec_argv.iter().map(|s| (*s).to_string()));
        args
    }

    fn spawn_worker_script(
        home_dir: &str,
        action: &str,
        envs: &[(&str, &str)],
        isolate_cgroup: bool,
    ) {
        let packaged = Path::new("/run/current-system/sw/bin/balonix-llama-server");
        let bash_bin = crate::harness::resolve_system_bin("bash");
        let script = crate::harness::resolve_balonix_root(home_dir)
            .join("scripts/ai/balonix-llama-server.sh");
        let argv_owned: Vec<String> = if packaged.exists() {
            vec![packaged.to_string_lossy().into_owned(), action.to_string()]
        } else if script.exists() {
            vec![
                bash_bin,
                script.to_string_lossy().into_owned(),
                action.to_string(),
            ]
        } else {
            return;
        };
        let argv: Vec<&str> = argv_owned.iter().map(|s| s.as_str()).collect();
        if isolate_cgroup {
            let systemd_run = crate::harness::resolve_system_bin("systemd-run");
            let detached_args = Self::build_detached_worker_args(&argv, envs);
            if Command::new(&systemd_run)
                .args(&detached_args)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok()
            {
                return;
            }
        }
        let mut cmd = Command::new(argv[0]);
        cmd.args(&argv[1..])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let _ = cmd.status();
    }

    /// Ensure the local out-of-process worker is awake when an On-Demand Tier 3 request arrives.
    pub fn ensure_worker_awake(&self, home_dir: &str) -> bool {
        let (host, port) = self.resolve_worker_target();
        if Self::is_tcp_reachable(&host, port, 250)
            || (host == "127.0.0.1" && Self::is_tcp_reachable("127.0.0.1", 8089, 200))
        {
            return true;
        }
        if host != "127.0.0.1" && host != "localhost" {
            return false;
        }
        // 1. Try systemd user service first; skip waiting 10s if systemd failed immediately.
        let sysctl_bin = crate::harness::resolve_system_bin("systemctl");
        let started = Command::new(&sysctl_bin)
            .args(["--user", "restart", "balonix-llama-server"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if started && Self::wait_for_tcp("127.0.0.1", 8089, 40, 250, 250) {
            return true;
        }
        // 2. Script fallback isolated in its own MemoryMax=8G transient unit (never harness 512M cgroup).
        Self::spawn_worker_script(home_dir, "start", &[], true);
        Self::wait_for_tcp("127.0.0.1", 8089, 40, 250, 250)
    }

    fn touch_activity_file(home_dir: &str, filename: &str) {
        if home_dir.is_empty() {
            return;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = fs::write(
            Path::new(home_dir)
                .join(".local/state/balonix")
                .join(filename),
            format!("{}\n", now),
        );
    }

    /// Update the local worker's last activity timestamp to prevent idle timeout.
    pub fn touch_worker_activity(home_dir: &str) {
        Self::touch_activity_file(home_dir, "llama-last-activity");
    }

    /// Update the embedding worker's last activity timestamp (`llama-last-activity-8090`).
    pub fn touch_embedding_activity(home_dir: &str) {
        Self::touch_activity_file(home_dir, "llama-last-activity-8090");
    }

    /// Ensure the lightweight CPU-only `embeddinggemma-2` worker (port 8090, 0 MB VRAM)
    /// is awake before falling back to lexical routing or waking Gemma 4.
    /// Skipped whenever `BALONIX_EMBEDDING_PORT` is explicitly overridden (offline tests/gates).
    pub fn ensure_embedding_worker_awake(&self, home_dir: &str) -> bool {
        if std::env::var_os("BALONIX_EMBEDDING_PORT").is_some() {
            return false;
        }
        if Self::is_tcp_reachable("127.0.0.1", 8090, 150) {
            return true;
        }
        // Ein gerade gescheiterter Startversuch blockiert 30 s lang keinen erneuten Versuch
        // (Negative-Cache) - das Routing fällt in der Zwischenzeit sauber zurück.
        if Self::embedding_wake_suppressed() {
            return false;
        }
        let sysctl_bin = crate::harness::resolve_system_bin("systemctl");
        let started = Command::new(&sysctl_bin)
            .args(["--user", "start", "balonix-embed-server"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !started {
            Self::spawn_worker_script(
                home_dir,
                "start",
                &[
                    ("BALONIX_LLAMA_PORT", "8090"),
                    ("BALONIX_LLAMA_EMBEDDINGS", "1"),
                    ("BALONIX_IDLE_TIMEOUT", "0"),
                ],
                true,
            );
        }
        // Kurzes Budget (6 × 100 ms Probe + 100 ms Pause ≈ max. 1,2 s) statt 6 s Blockade.
        if Self::wait_for_tcp("127.0.0.1", 8090, 6, 100, 100) {
            Self::note_embedding_wake(false);
            Self::touch_embedding_activity(home_dir);
            return true;
        }
        Self::note_embedding_wake(true);
        false
    }

    /// Gracefully release local worker to Standby (0 MB VRAM footprint).
    pub fn release_worker_to_standby(home_dir: &str) {
        let sysctl_bin = crate::harness::resolve_system_bin("systemctl");
        let _ = Command::new(&sysctl_bin)
            .args(["--user", "stop", "balonix-llama-server"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        Self::spawn_worker_script(home_dir, "standby", &[], false);
    }

    /// Check if gaming or creative applications are running to prioritize GPU VRAM and resources.
    pub fn is_gaming_or_creative_workload_active() -> bool {
        let Ok(entries) = fs::read_dir("/proc") else {
            return false;
        };

        const HEAVY_PROCESS_NAMES: &[&str] = &[
            "steam",
            "steamwebhelper",
            "gamescope",
            "lutris",
            "heroic",
            "wine",
            "wine64",
            "proton",
            "blender",
            "resolve",
            "obs",
            "gimp",
            "krita",
            "inkscape",
            "freecad",
            "kdenlive",
        ];

        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !file_name.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }

            let comm_path = path.join("comm");
            if let Ok(comm) = fs::read_to_string(comm_path) {
                let comm_clean = comm.trim().to_lowercase();
                if comm_clean.starts_with("systemd") {
                    continue;
                }
                if HEAVY_PROCESS_NAMES.iter().any(|&name| comm_clean == name) {
                    return true;
                }
            }
        }
        false
    }

    /// Compute a semantic embedding vector for `text` via a dedicated embedding worker.
    ///
    /// The embedding model (`embeddinggemma-2`) is intentionally kept separate from the
    /// reasoning model: it must stay resident (Tier 1, ~310 MB) while Gemma 4 E2B is
    /// loaded on demand. A dedicated worker is expected on `BALONIX_EMBEDDING_PORT`
    /// (default `8090`), started with `llama-server --embeddings`.
    ///
    /// Returns `Err` immediately when no embedding worker is reachable, so callers can
    /// fall back without paying a network timeout.
    pub fn embed_text(&self, home_dir: &str, text: &str) -> Result<Vec<f32>, String> {
        let port = resolve_embedding_port();
        if !text.is_empty() {
            if let Ok(mut guard) = embedding_query_cache().lock() {
                if let Some(hit) =
                    cache_lookup_in(&mut guard, port, text, Instant::now(), EMBED_CACHE_TTL)
                {
                    return Ok(hit);
                }
            }
        }
        let mut batch = self.embed_texts(home_dir, &[text.to_string()])?;
        let vec = batch
            .pop()
            .ok_or_else(|| "Embedding-Worker lieferte keinen Vektor.".to_string())?;
        if !text.is_empty() && !vec.is_empty() {
            if let Ok(mut guard) = embedding_query_cache().lock() {
                cache_store_in(
                    &mut guard,
                    port,
                    text.to_string(),
                    vec.clone(),
                    Instant::now(),
                    EMBED_CACHE_CAPACITY,
                );
            }
        }
        Ok(vec)
    }

    /// Compute semantic embedding vectors for a batch of texts in chunks of 32
    /// via the dedicated embedding worker (`/v1/embeddings`).
    pub fn embed_texts(&self, home_dir: &str, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }

        let host = "127.0.0.1".to_string();
        let port = resolve_embedding_port();

        if !Self::is_tcp_reachable(&host, port, 150)
            && !(port == 8090 && self.ensure_embedding_worker_awake(home_dir))
        {
            return Err(format!(
                "Kein Embedding-Worker auf {}:{} erreichbar (Standby oder nicht gestartet).",
                host, port
            ));
        }
        if port == 8090 {
            Self::touch_embedding_activity(home_dir);
        }

        let key_path = format!("{}/.local/state/balonix/llama-api-key", home_dir);
        let auth_header = fs::read_to_string(&key_path)
            .ok()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty() && !k.contains(['\r', '\n']))
            .map(|k| format!("Authorization: Bearer {}\r\n", k))
            .unwrap_or_default();

        const CHUNK_SIZE: usize = 32;
        let mut all_vectors = Vec::with_capacity(texts.len());

        for chunk in texts.chunks(CHUNK_SIZE) {
            let payload = if chunk.len() == 1 {
                serde_json::json!({ "input": chunk[0], "model": "embedding" }).to_string()
            } else {
                serde_json::json!({ "input": chunk, "model": "embedding" }).to_string()
            };

            let read_timeout = if chunk.len() > 1 {
                Duration::from_secs(20)
            } else {
                Duration::from_secs(3)
            };
            let clean_json =
                Self::post_embedding_json(&host, port, &auth_header, &payload, read_timeout)?;

            let parsed: serde_json::Value = serde_json::from_str(&clean_json)
                .map_err(|e| format!("Embedding-JSON-Fehler: {}", e))?;

            if let Some(data_arr) = parsed.get("data").and_then(|d| d.as_array()) {
                let mut indexed: Vec<(usize, Vec<f32>)> = Vec::with_capacity(data_arr.len());
                for (pos, entry) in data_arr.iter().enumerate() {
                    let idx = entry
                        .get("index")
                        .and_then(|v| v.as_u64())
                        .map(|u| u as usize)
                        .unwrap_or(pos);
                    if let Some(vec) = entry.get("embedding").and_then(|e| e.as_array()) {
                        let values: Vec<f32> = vec
                            .iter()
                            .filter_map(|v| v.as_f64().map(|f| f as f32))
                            .collect();
                        if !values.is_empty() {
                            indexed.push((idx, values));
                        }
                    }
                }
                indexed.sort_by_key(|(idx, _)| *idx);
                if indexed.len() == chunk.len() {
                    for (_, vec) in indexed {
                        all_vectors.push(vec);
                    }
                    continue;
                }
            }

            if let Some(msg) = parsed
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
            {
                return Err(format!("Embedding-Worker-Fehler: {}", msg));
            }

            return Err("Embedding-Worker lieferte unvollständige Vektoren.".to_string());
        }

        Ok(all_vectors)
    }

    /// Live-Snapshot des Embedding-Workers für Diagnose/Doctor: Port, tatsächlich
    /// ausgelieferter Modellname, Vektor-Dimension und Health-Status.
    ///
    /// Degradiert sauber: nicht erreichbarer Worker → `Unreachable` (kein Panic),
    /// kaputte Antwort → `Error`. Wird u. a. von `tests/embedding_model_switch_tests.rs`
    /// genutzt, um einen Modellwechsel auf demselben Port zu beobachten.
    pub fn embedding_worker_diagnostics(home_dir: &str) -> EmbeddingWorkerDiagnostics {
        let port = resolve_embedding_port();
        let host = "127.0.0.1";
        if !Self::is_tcp_reachable(host, port, 150) {
            return EmbeddingWorkerDiagnostics {
                port,
                model: None,
                dimensions: None,
                health: EmbeddingWorkerHealth::Unreachable,
            };
        }

        let key_path = format!("{}/.local/state/balonix/llama-api-key", home_dir);
        let auth_header = fs::read_to_string(&key_path)
            .ok()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty() && !k.contains(['\r', '\n']))
            .map(|k| format!("Authorization: Bearer {}\r\n", k))
            .unwrap_or_default();

        let payload = serde_json::json!({
            "input": "balonix-embedding-diagnostic-probe",
            "model": "embedding"
        })
        .to_string();

        let parsed = match Self::post_embedding_json(
            host,
            port,
            &auth_header,
            &payload,
            Duration::from_secs(3),
        )
        .and_then(|body| {
            serde_json::from_str::<serde_json::Value>(&body)
                .map_err(|e| format!("Embedding-JSON-Fehler: {}", e))
        }) {
            Ok(value) => value,
            Err(_) => {
                return EmbeddingWorkerDiagnostics {
                    port,
                    model: None,
                    dimensions: None,
                    health: EmbeddingWorkerHealth::Error,
                }
            }
        };

        let model = parsed
            .get("model")
            .and_then(|m| m.as_str())
            .map(str::to_string);
        let dimensions = parsed
            .get("data")
            .and_then(|d| d.as_array())
            .and_then(|a| a.first())
            .and_then(|e| e.get("embedding"))
            .and_then(|e| e.as_array())
            .map(|a| a.len());

        let health = if dimensions.is_some() {
            EmbeddingWorkerHealth::Ready
        } else {
            EmbeddingWorkerHealth::Error
        };
        EmbeddingWorkerDiagnostics {
            port,
            model,
            dimensions,
            health,
        }
    }

    /// Sendet einen Embedding-Request und liefert den JSON-Body (HTTP-Header entfernt).
    /// Gemeinsame Basis für `embed_texts` und `embedding_worker_diagnostics`.
    fn post_embedding_json(
        host: &str,
        port: u16,
        auth_header: &str,
        payload: &str,
        read_timeout: Duration,
    ) -> Result<String, String> {
        let addr = (host, port)
            .to_socket_addrs()
            .map_err(|e| format!("Embedding-Worker-Adresse ungültig: {}", e))?
            .next()
            .ok_or_else(|| "Keine gültige Embedding-Worker-Adresse".to_string())?;

        let req = format!(
            "POST /v1/embeddings HTTP/1.1\r\nHost: {}:{}\r\n{}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            host,
            port,
            auth_header,
            payload.len(),
            payload
        );

        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(400))
            .map_err(|e| format!("Embedding-Worker-Verbindung fehlgeschlagen: {}", e))?;
        let _ = stream.set_read_timeout(Some(read_timeout));
        stream
            .write_all(req.as_bytes())
            .map_err(|e| format!("Embedding-Anfrage fehlgeschlagen: {}", e))?;

        let mut resp_buf = String::new();
        stream
            .read_to_string(&mut resp_buf)
            .map_err(|e| format!("Embedding-Antwort fehlgeschlagen: {}", e))?;

        let json_start = resp_buf.find("\r\n\r\n").map(|i| i + 4).unwrap_or(0);
        let json_body = &resp_buf[json_start..];
        let clean_json = match (json_body.find('{'), json_body.rfind('}')) {
            (Some(first), Some(last)) if last > first => &json_body[first..=last],
            _ => json_body,
        };
        Ok(clean_json.to_string())
    }

    /// Perform an isolated, crash-safe completion call to the out-of-process worker.
    /// If the worker completes while UI is closed, the caller stores the result and returns to Standby.
    pub fn invoke_on_demand_llm(
        &self,
        home_dir: &str,
        system_prompt: &str,
        user_prompt: &str,
        max_tokens: u32,
    ) -> Result<String, String> {
        self.invoke_on_demand_llm_with_schema(
            home_dir,
            system_prompt,
            user_prompt,
            max_tokens,
            None,
        )
    }

    /// Perform an on-demand LLM completion optionally constrained by a strict JSON Schema (`M4.1`).
    pub fn invoke_on_demand_llm_with_schema(
        &self,
        home_dir: &str,
        system_prompt: &str,
        user_prompt: &str,
        max_tokens: u32,
        json_schema: Option<&serde_json::Value>,
    ) -> Result<String, String> {
        let mut payload = serde_json::json!({
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt}
            ],
            "temperature": 0.2,
            "max_tokens": max_tokens,
            "stream": false
        });
        if let Some(schema) = json_schema {
            payload["response_format"] = serde_json::json!({
                "type": "json_schema",
                "json_schema": {
                    "name": "balonix_structured_output",
                    "strict": true,
                    "schema": schema
                }
            });
        }
        self.send_chat_completion_payload(home_dir, payload)
    }

    /// Perform an on-demand multimodal vision completion using `gemma-4-E2B` + `mmproj`.
    pub fn invoke_on_demand_vision(
        &self,
        home_dir: &str,
        system_prompt: &str,
        user_prompt: &str,
        jpeg_bytes: &[u8],
        max_tokens: u32,
    ) -> Result<String, String> {
        let b64 = crate::harness::base64_encode(jpeg_bytes);
        let data_url = format!("data:image/jpeg;base64,{}", b64);
        let payload = serde_json::json!({
            "messages": [
                {"role": "system", "content": system_prompt},
                {
                    "role": "user",
                    "content": [
                        {"type": "text", "text": user_prompt},
                        {"type": "image_url", "image_url": {"url": data_url}}
                    ]
                }
            ],
            "temperature": 0.2,
            "max_tokens": max_tokens,
            "stream": false
        });
        self.send_chat_completion_payload(home_dir, payload)
    }

    fn send_chat_completion_payload(
        &self,
        home_dir: &str,
        payload: serde_json::Value,
    ) -> Result<String, String> {
        crate::harness::stage::report(home_dir, 3, "STARTING COMPUTE WORKER…");
        let _ = self.ensure_worker_awake(home_dir);
        Self::touch_worker_activity(home_dir);
        let (host, port) = self.resolve_worker_target();

        let target_port = if Self::is_tcp_reachable(&host, port, 300) {
            port
        } else if host == "127.0.0.1" && Self::is_tcp_reachable("127.0.0.1", 8089, 300) {
            8089
        } else {
            return Err(format!(
                "Out-of-Process Compute Worker ({}:{}) ist im Standby oder nicht erreichbar.",
                host, port
            ));
        };

        let body = payload.to_string();
        let key_path = format!("{}/.local/state/balonix/llama-api-key", home_dir);
        let is_local_host = host == "127.0.0.1" || host == "localhost" || host == "::1";
        let auth_header = if is_local_host {
            fs::read_to_string(&key_path)
                .ok()
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty() && !k.contains(['\r', '\n']))
                .map(|k| format!("Authorization: Bearer {}\r\n", k))
                .unwrap_or_default()
        } else {
            String::new()
        };

        let req = format!(
            "POST /v1/chat/completions HTTP/1.1\r\nHost: {}:{}\r\n{}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            host,
            target_port,
            auth_header,
            body.len(),
            body
        );

        let addr_str = format!("{}:{}", host, target_port);
        let addr = addr_str
            .to_socket_addrs()
            .map_err(|e| e.to_string())?
            .next()
            .ok_or_else(|| "Keine gültige Worker-Adresse".to_string())?;

        let mut result = Err("Keine Antwort vom Compute Worker erhalten.".to_string());
        // Harte Obergrenze für den GESAMTEN Aufruf. Vorher: 24 Versuche mit je
        // 45 s Lese-Timeout. Ein Port, der Verbindungen annimmt, aber nie
        // antwortet (halb gestorbener Server), kostete damit bis zu 18 Minuten —
        // gemessen im Gate-Lauf: 11 Minuten Stillstand bei 0 % CPU.
        let budget = Duration::from_secs(120);
        let deadline = std::time::Instant::now() + budget;
        for attempt in 0..24 {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return Err(format!(
                    "Keine Antwort vom Compute Worker innerhalb von {} s — Verbindung angenommen, aber keine Daten geliefert.",
                    budget.as_secs()
                ));
            }
            let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_secs(2)) {
                Ok(s) => s,
                Err(e) => {
                    if attempt < 23 {
                        std::thread::sleep(Duration::from_millis(350));
                        continue;
                    }
                    return Err(format!("Verbindung zum Worker fehlgeschlagen: {}", e));
                }
            };
            let _ = stream.set_read_timeout(Some(remaining.min(Duration::from_secs(20))));
            if let Err(e) = stream.write_all(req.as_bytes()) {
                if attempt < 23 {
                    std::thread::sleep(Duration::from_millis(350));
                    continue;
                }
                return Err(format!("Senden an Worker fehlgeschlagen: {}", e));
            }

            let mut resp_buf = String::new();
            if let Err(e) = stream.read_to_string(&mut resp_buf) {
                if attempt < 23 {
                    std::thread::sleep(Duration::from_millis(350));
                    continue;
                }
                return Err(format!("Lesen vom Worker fehlgeschlagen: {}", e));
            }

            // If llama-server is still warming up weights into GPU VRAM (HTTP 503 Loading model), wait & retry
            if (resp_buf.contains("503 Service Unavailable") || resp_buf.contains("Loading model"))
                && attempt < 23
            {
                crate::harness::stage::report(home_dir, 3, "LOADING MODEL INTO VRAM…");
                std::thread::sleep(Duration::from_millis(350));
                continue;
            }

            let json_start = resp_buf.find("\r\n\r\n").map(|i| i + 4).unwrap_or(0);
            let json_body = &resp_buf[json_start..];

            let clean_json = if let Some(first_brace) = json_body.find('{') {
                if let Some(last_brace) = json_body.rfind('}') {
                    &json_body[first_brace..=last_brace]
                } else {
                    json_body
                }
            } else {
                json_body
            };

            let parsed: serde_json::Value = serde_json::from_str(clean_json)
                .map_err(|e| format!("Worker JSON-Fehler: {}", e))?;

            if let Some(err_msg) = parsed
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
            {
                result = Err(format!("Worker-Fehler: {}", err_msg));
            } else if let Some(content) = parsed
                .get("choices")
                .and_then(|c| c.get(0))
                .and_then(|c| c.get("message"))
                .and_then(|m| m.get("content"))
                .and_then(|t| t.as_str())
            {
                result = Ok(content.trim().to_string());
            }
            break;
        }

        // Standby VRAM Management:
        // If gaming or creative workload is active, release worker VRAM immediately to ensure 0% interference!
        // Otherwise, update last activity so the background idle watchdog can release VRAM after timeout.
        if Self::is_gaming_or_creative_workload_active() {
            Self::release_worker_to_standby(home_dir);
        } else {
            Self::touch_worker_activity(home_dir);
        }

        result
    }
}

#[cfg(test)]
mod tests;
