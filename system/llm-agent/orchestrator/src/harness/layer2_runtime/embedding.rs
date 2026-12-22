//! Embedding-Worker (`:8090`), LRU-Query-Cache & non-blockierender Wakeup.
//! Aus `layer2_runtime.rs` extrahiert (R-01 / P0-4).

use super::ComputeRuntimeManager;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub(super) const EMBED_CACHE_CAPACITY: usize = 64;
pub(super) const EMBED_CACHE_TTL: Duration = Duration::from_secs(300);
pub(super) const EMBED_REACHABILITY_TIMEOUT_MS: u64 = 120;
pub(super) const EMBED_SINGLE_READ_TIMEOUT: Duration = Duration::from_secs(3);
pub(super) const EMBED_BATCH_READ_TIMEOUT: Duration = Duration::from_secs(5);
const EMBED_WAKE_BACKOFF: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub(super) struct CachedEmbedding {
    port: u16,
    text: String,
    vector: Vec<f32>,
    cached_at: Instant,
}

fn embedding_query_cache() -> &'static Mutex<VecDeque<CachedEmbedding>> {
    static CACHE: OnceLock<Mutex<VecDeque<CachedEmbedding>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(VecDeque::with_capacity(EMBED_CACHE_CAPACITY)))
}

pub(super) fn resolve_embedding_port() -> u16 {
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

pub(super) fn cache_lookup_in(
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

pub(super) fn cache_store_in(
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

fn embedding_wake_backoff() -> &'static Mutex<Option<Instant>> {
    static BACKOFF: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    BACKOFF.get_or_init(|| Mutex::new(None))
}

pub(super) fn embedding_wake_suppressed() -> bool {
    embedding_wake_backoff()
        .lock()
        .map(|guard| {
            guard
                .map(|t| t.elapsed() < EMBED_WAKE_BACKOFF)
                .unwrap_or(false)
        })
        .unwrap_or(false)
}

pub(super) fn note_embedding_wake(failed: bool) {
    if let Ok(mut guard) = embedding_wake_backoff().lock() {
        *guard = if failed { Some(Instant::now()) } else { None };
    }
}

pub(super) fn embedding_read_timeout(chunk_len: usize) -> Duration {
    if chunk_len > 1 {
        EMBED_BATCH_READ_TIMEOUT
    } else {
        EMBED_SINGLE_READ_TIMEOUT
    }
}

fn load_local_auth_header(home_dir: &str) -> String {
    let key_path = format!("{}/.local/state/balonix/llama-api-key", home_dir);
    fs::read_to_string(&key_path)
        .ok()
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty() && !k.contains(['\r', '\n']))
        .map(|k| format!("Authorization: Bearer {}\r\n", k))
        .unwrap_or_default()
}

impl ComputeRuntimeManager {
    /// Update the embedding worker's last activity timestamp (`llama-last-activity-8090`).
    pub fn touch_embedding_activity(home_dir: &str) {
        Self::touch_activity_file(home_dir, "llama-last-activity-8090");
    }

    #[cfg(test)]
    pub(super) fn embedding_wake_suppressed() -> bool {
        embedding_wake_suppressed()
    }

    #[cfg(test)]
    pub(super) fn note_embedding_wake(failed: bool) {
        note_embedding_wake(failed);
    }

    /// Triggers an asynchronous, isolated wake for the CPU-only embedding worker (port 8090)
    /// without stalling the hot routing path. Sets negative-cache backoff before spawning
    /// so concurrent misses never launch a storm of wake attempts.
    fn trigger_embedding_wake_async(home_dir: &str) {
        if std::env::var_os("BALONIX_EMBEDDING_PORT").is_some() || embedding_wake_suppressed() {
            return;
        }
        note_embedding_wake(true);
        let home = home_dir.to_string();
        let _ = std::thread::Builder::new()
            .name("balonix-embed-wake".to_string())
            .spawn(move || {
                Self::start_embedding_worker_detached(&home);
            });
    }

    fn start_embedding_worker_detached(home_dir: &str) {
        let sysctl_bin = crate::harness::resolve_system_bin("systemctl");
        let started = Command::new(&sysctl_bin)
            .args(["--user", "start", "--no-block", "balonix-embed-server"])
            .stdin(Stdio::null())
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
    }

    /// Checks whether the lightweight CPU-only `embeddinggemma-2` worker (port 8090, 0 MB VRAM)
    /// is already reachable (`<= 120 ms`). If unreachable, triggers a detached non-blocking start
    /// (preserving `systemd-run --user --property=Type=forking --property=MemoryMax=8G` isolation)
    /// and returns `false` immediately so routing falls back cleanly instead of stalling.
    /// Skipped whenever `BALONIX_EMBEDDING_PORT` is explicitly overridden (offline tests/gates).
    pub fn ensure_embedding_worker_awake(&self, home_dir: &str) -> bool {
        if std::env::var_os("BALONIX_EMBEDDING_PORT").is_some() {
            return false;
        }
        if Self::is_tcp_reachable("127.0.0.1", 8090, EMBED_REACHABILITY_TIMEOUT_MS) {
            note_embedding_wake(false);
            Self::touch_embedding_activity(home_dir);
            return true;
        }
        if embedding_wake_suppressed() {
            return false;
        }
        note_embedding_wake(true);
        Self::start_embedding_worker_detached(home_dir);
        if Self::is_tcp_reachable("127.0.0.1", 8090, EMBED_REACHABILITY_TIMEOUT_MS) {
            note_embedding_wake(false);
            Self::touch_embedding_activity(home_dir);
            return true;
        }
        false
    }

    /// Compute a semantic embedding vector for `text` via a dedicated embedding worker.
    ///
    /// Returns `Err` immediately when no embedding worker is reachable (`<= 120 ms` probe),
    /// triggering a non-blocking wake for subsequent prompts on port `8090`.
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

        let host = "127.0.0.1";
        let port = resolve_embedding_port();

        if !Self::is_tcp_reachable(host, port, EMBED_REACHABILITY_TIMEOUT_MS) {
            if port == 8090 {
                Self::trigger_embedding_wake_async(home_dir);
            }
            return Err(format!(
                "Kein Embedding-Worker auf {}:{} erreichbar (Standby oder nicht gestartet).",
                host, port
            ));
        }
        if port == 8090 {
            note_embedding_wake(false);
            Self::touch_embedding_activity(home_dir);
        }

        let auth_header = load_local_auth_header(home_dir);
        const CHUNK_SIZE: usize = 32;
        let mut all_vectors = Vec::with_capacity(texts.len());

        for chunk in texts.chunks(CHUNK_SIZE) {
            let payload = if chunk.len() == 1 {
                serde_json::json!({ "input": chunk[0], "model": "embedding" }).to_string()
            } else {
                serde_json::json!({ "input": chunk, "model": "embedding" }).to_string()
            };

            let read_timeout = embedding_read_timeout(chunk.len());
            let clean_json =
                Self::post_embedding_json(host, port, &auth_header, &payload, read_timeout)?;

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
    pub fn embedding_worker_diagnostics(home_dir: &str) -> EmbeddingWorkerDiagnostics {
        let port = resolve_embedding_port();
        let host = "127.0.0.1";
        if !Self::is_tcp_reachable(host, port, EMBED_REACHABILITY_TIMEOUT_MS) {
            return EmbeddingWorkerDiagnostics {
                port,
                model: None,
                dimensions: None,
                health: EmbeddingWorkerHealth::Unreachable,
            };
        }

        let auth_header = load_local_auth_header(home_dir);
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
            EMBED_SINGLE_READ_TIMEOUT,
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
}
