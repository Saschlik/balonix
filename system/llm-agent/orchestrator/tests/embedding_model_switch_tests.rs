//! Integrationstest für den Embedding-Modellwechsel.
//!
//! Deckt ab:
//! 1. Default-Embedding-Modell (Lineup-Deskriptor + Default-Port 8090).
//! 2. Umschalten der Konfiguration (`BALONIX_EMBEDDING_PORT`) auf einen anderen
//!    Worker mit anderem Modellnamen und anderer Vektor-Dimension.
//! 3. Modell-Diagnostik (`ComputeRuntimeManager::embedding_worker_diagnostics`)
//!    meldet Modellname, Dimension und Status korrekt.
//! 4. Nicht erreichbares Modell degradiert sauber (Err/Unreachable) statt zu panicen.
//!
//! Der Mock-Worker spricht das OpenAI-kompatible `/v1/embeddings`-Protokoll,
//! das auch `llama-server --embeddings` verwendet. Kein Netzwerk nötig.

use balonixos_orchestrator::harness::layer1_weights::{default_model_lineup, ModelTier};
use balonixos_orchestrator::harness::layer2_runtime::{
    ComputeEndpoint, ComputeRuntimeManager, EmbeddingWorkerDiagnostics, EmbeddingWorkerHealth,
};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Serialisiert Env-Var-Manipulation und globale Embedding-Caches zwischen Tests.
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn lock_env() -> std::sync::MutexGuard<'static, ()> {
    ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn temp_home() -> String {
    let dir = std::env::temp_dir().join(format!("balonix-embed-switch-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    dir.to_string_lossy().into_owned()
}

struct MockState {
    model: Mutex<String>,
    dimensions: AtomicUsize,
    served: AtomicUsize,
}

/// Minimaler Embedding-Worker: antwortet auf `/v1/embeddings` mit einem Vektor
/// der konfigurierten Dimension und dem konfigurierten Modellnamen.
struct MockEmbeddingWorker {
    port: u16,
    state: Arc<MockState>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MockEmbeddingWorker {
    fn start(model: &str, dimensions: usize) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("Mock-Worker bind");
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().expect("local_addr").port();
        let state = Arc::new(MockState {
            model: Mutex::new(model.to_string()),
            dimensions: AtomicUsize::new(dimensions),
            served: AtomicUsize::new(0),
        });
        let stop = Arc::new(AtomicBool::new(false));

        let worker_state = Arc::clone(&state);
        let worker_stop = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            while !worker_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        serve_connection(stream, &worker_state);
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });

        Self {
            port,
            state,
            stop,
            handle: Some(handle),
        }
    }

    fn port(&self) -> u16 {
        self.port
    }

    fn switch_model(&self, model: &str, dimensions: usize) {
        *self.state.model.lock().unwrap() = model.to_string();
        self.state.dimensions.store(dimensions, Ordering::SeqCst);
    }

    fn served_requests(&self) -> usize {
        self.state.served.load(Ordering::SeqCst)
    }
}

impl Drop for MockEmbeddingWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn serve_connection(mut stream: TcpStream, state: &MockState) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];

    // Header lesen, bis \r\n\r\n erscheint (Reachability-Probes schließen sofort → Ok(0)).
    let header_end = loop {
        match stream.read(&mut tmp) {
            Ok(0) => return,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
            }
            Err(_) => return,
        }
    };

    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let content_length = head
        .lines()
        .find_map(|line| {
            let lower = line.to_ascii_lowercase();
            lower
                .strip_prefix("content-length:")
                .and_then(|v| v.trim().parse::<usize>().ok())
        })
        .unwrap_or(0);

    while buf.len() < header_end + content_length {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(_) => break,
        }
    }

    let model = state.model.lock().unwrap().clone();
    let dimensions = state.dimensions.load(Ordering::SeqCst);
    let embedding: Vec<f32> = (0..dimensions).map(|i| (i as f32) * 0.001).collect();
    let body = serde_json::json!({
        "object": "list",
        "model": model,
        "data": [{ "object": "embedding", "index": 0, "embedding": embedding }]
    })
    .to_string();

    state.served.fetch_add(1, Ordering::SeqCst);

    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn runtime() -> ComputeRuntimeManager {
    ComputeRuntimeManager::new(ComputeEndpoint::default())
}

/// (1) Das Standard-Embedding-Modell ist im reproduzierbaren Lineup definiert und
/// der Default-Port ist 8090, solange `BALONIX_EMBEDDING_PORT` nicht gesetzt ist.
#[test]
fn default_embedding_model_and_port_are_reported() {
    let _guard = lock_env();
    std::env::remove_var("BALONIX_EMBEDDING_PORT");

    let home = temp_home();
    let lineup = default_model_lineup(&home);
    let embedding = lineup
        .iter()
        .find(|m| m.tier == ModelTier::Tier1PerceptualEmbedding)
        .expect("Default-Lineup muss ein Tier-1-Embedding-Modell enthalten");

    assert_eq!(embedding.id, "embedding-gemma-2");
    assert_eq!(embedding.tier, ModelTier::Tier1PerceptualEmbedding);
    assert!(embedding.display_name.contains("EmbeddingGemma 2"));
    assert_eq!(
        embedding.path.file_name().unwrap().to_string_lossy(),
        "embeddinggemma-2-Q8_0.gguf"
    );
    assert_eq!(embedding.estimated_vram_mb, 310);
    assert_eq!(embedding.total_layers, 24);

    // Ohne Override zeigt die Diagnostik auf den Standard-Port. Ob dort ein
    // Worker läuft, ist umgebungsabhängig – der Port ist der stabile Teil.
    let diag = ComputeRuntimeManager::embedding_worker_diagnostics(&home);
    assert_eq!(diag.port, 8090, "Default-Port muss 8090 sein");
}

/// (2)+(3) Umschalten auf ein anderes Modell/eine andere Dimension über die
/// Env-Konfiguration; die Diagnostik muss den Wechsel korrekt melden.
#[test]
fn switching_embedding_model_updates_diagnostics() {
    let _guard = lock_env();
    let home = temp_home();

    let worker_a = MockEmbeddingWorker::start("embeddinggemma-2", 768);
    std::env::set_var("BALONIX_EMBEDDING_PORT", worker_a.port().to_string());

    let diag_a: EmbeddingWorkerDiagnostics =
        ComputeRuntimeManager::embedding_worker_diagnostics(&home);
    assert_eq!(diag_a.port, worker_a.port());
    assert_eq!(diag_a.health, EmbeddingWorkerHealth::Ready);
    assert_eq!(diag_a.model.as_deref(), Some("embeddinggemma-2"));
    assert_eq!(diag_a.dimensions, Some(768));

    let vec_a = runtime()
        .embed_text(&home, "modellwechsel probe alpha")
        .expect("Embedding von Worker A");
    assert_eq!(vec_a.len(), 768);

    // Konfiguration auf einen anderen Worker mit anderem Modell + Dimension umschalten.
    let worker_b = MockEmbeddingWorker::start("bge-m3", 1024);
    std::env::set_var("BALONIX_EMBEDDING_PORT", worker_b.port().to_string());

    let diag_b = ComputeRuntimeManager::embedding_worker_diagnostics(&home);
    assert_eq!(diag_b.port, worker_b.port());
    assert_eq!(diag_b.health, EmbeddingWorkerHealth::Ready);
    assert_eq!(diag_b.model.as_deref(), Some("bge-m3"));
    assert_eq!(diag_b.dimensions, Some(1024));
    assert_ne!(
        diag_a.dimensions, diag_b.dimensions,
        "Dimension muss den Modellwechsel widerspiegeln"
    );
    assert_ne!(diag_a.model, diag_b.model, "Modellname muss wechseln");

    let vec_b = runtime()
        .embed_text(&home, "modellwechsel probe beta")
        .expect("Embedding von Worker B");
    assert_eq!(vec_b.len(), 1024);

    // Modellwechsel auf demselben Worker (Neustart mit anderem Modell simulieren).
    worker_b.switch_model("bge-small-de", 384);
    let diag_c = ComputeRuntimeManager::embedding_worker_diagnostics(&home);
    assert_eq!(diag_c.model.as_deref(), Some("bge-small-de"));
    assert_eq!(diag_c.dimensions, Some(384));

    assert!(worker_a.served_requests() >= 2);
    assert!(worker_b.served_requests() >= 2);

    std::env::remove_var("BALONIX_EMBEDDING_PORT");
}

/// (4) Nicht erreichbares Modell: sauberer Fallback/Fehler statt Panic.
#[test]
fn unreachable_embedding_model_degrades_without_panic() {
    let _guard = lock_env();
    let home = temp_home();
    // Port 1 ist ohne Root nicht bindbar → garantiert kein Worker (offline-Gate-Konvention).
    std::env::set_var("BALONIX_EMBEDDING_PORT", "1");

    let diag = ComputeRuntimeManager::embedding_worker_diagnostics(&home);
    assert_eq!(diag.port, 1);
    assert_eq!(diag.health, EmbeddingWorkerHealth::Unreachable);
    assert_eq!(diag.model, None);
    assert_eq!(diag.dimensions, None);

    let result = runtime().embed_text(&home, "offline probe");
    let err = result.expect_err("nicht erreichbarer Worker muss Err liefern, nicht Ok");
    assert!(
        err.contains("Kein Embedding-Worker"),
        "unerwartete Fehlermeldung: {err}"
    );

    // Bei explizit gesetztem Port darf kein Worker gestartet werden.
    assert!(!runtime().ensure_embedding_worker_awake(&home));

    std::env::remove_var("BALONIX_EMBEDDING_PORT");
}
