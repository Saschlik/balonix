//! BalonixOS Balo-Engine: High-Performance Asynchronous Agent Backend in Rust.
//!
//! - Tokio Async Multi-threaded Runtime.
//! - Non-blocking Unix Domain Socket Server (< 5 ms IPC overhead).
//! - POSIX Zero-Copy Shared Memory Ring Buffer for high-throughput artifacts.
//! - ReAct Execution Loop & OS Tool-Calling Harnesse (Niri, Astal, LLM).
//! - Zero Mutex contention: lock-free atomic counters & async channels.

pub mod context;
pub mod error;
pub mod ipc;
pub mod react;
pub mod shm;
pub mod tools;

use error::EngineError;
use ipc::{AsyncIpcServer, IpcMsgType, IpcPacket};
use react::ReActEngine;
use shm::SharedMemoryRing;
use tools::ToolRegistry;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc};

#[derive(Debug, Clone)]
pub struct BaloEngineConfig {
    pub socket_path: PathBuf,
    pub shm_name: String,
    pub shm_capacity: usize,
}

impl Default for BaloEngineConfig {
    fn default() -> Self {
        let uid = std::fs::metadata("/proc/self")
            .map(|m| {
                use std::os::unix::fs::MetadataExt;
                m.uid()
            })
            .unwrap_or(1000);

        Self {
            socket_path: AsyncIpcServer::resolve_socket_path(),
            shm_name: format!("/balonix_shm_{}", uid),
            shm_capacity: shm::DEFAULT_SHM_CAPACITY,
        }
    }
}

pub struct BaloEngine {
    config: BaloEngineConfig,
    shm_ring: Arc<SharedMemoryRing>,
    tool_registry: Arc<ToolRegistry>,
    react_engine: Arc<ReActEngine>,
    is_running: Arc<AtomicBool>,
}

impl BaloEngine {
    /// Initializes the Balo Engine backend and creates POSIX shared memory ring buffer.
    pub fn new(config: BaloEngineConfig) -> Result<Self, EngineError> {
        let shm_ring = Arc::new(SharedMemoryRing::create_or_open(
            &config.shm_name,
            config.shm_capacity,
            true,
        )?);

        let tool_registry = Arc::new(ToolRegistry::new());
        let react_engine = Arc::new(ReActEngine::new(tool_registry.clone()));

        Ok(Self {
            config,
            shm_ring,
            tool_registry,
            react_engine,
            is_running: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Returns the shared memory ring buffer reference.
    pub fn shm_ring(&self) -> Arc<SharedMemoryRing> {
        self.shm_ring.clone()
    }

    /// Returns the tool registry reference.
    pub fn tool_registry(&self) -> Arc<ToolRegistry> {
        self.tool_registry.clone()
    }

    /// Spawns the Tokio async runtime and starts the Balo Engine daemon.
    pub async fn run_async(&self) -> Result<(), EngineError> {
        self.is_running.store(true, Ordering::Release);

        let (tx_incoming, mut rx_incoming) = mpsc::channel::<IpcPacket>(1024);
        let (tx_broadcast, _) = broadcast::channel::<IpcPacket>(2048);

        let ipc_server =
            AsyncIpcServer::new(self.config.socket_path.clone(), Some(self.shm_ring.clone()))
                .with_react(self.react_engine.clone());

        let tx_bcast_server = tx_broadcast.clone();
        // Spawn IPC socket listener in background
        let server_handle = tokio::spawn(async move {
            if let Err(e) = ipc_server.run_server(tx_incoming, tx_bcast_server).await {
                eprintln!("BaloEngine: IPC Server terminated with error: {}", e);
            }
        });

        println!(
            "🦀 BalonixOS Balo-Engine active [Tokio Runtime, UDS: {}, SHM: {} ({} MiB)]",
            self.config.socket_path.display(),
            self.config.shm_name,
            self.config.shm_capacity / (1024 * 1024)
        );

        // Central asynchronous event-dispatch loop
        let react = self.react_engine.clone();
        let is_running = self.is_running.clone();

        while is_running.load(Ordering::Acquire) {
            tokio::select! {
                Some(packet) = rx_incoming.recv() => {
                    let tx_out = tx_broadcast.clone();
                    let react_clone = react.clone();

                    tokio::spawn(async move {
                        match packet.msg_type {
                            IpcMsgType::Ping => {
                                let pong = IpcPacket {
                                    msg_type: IpcMsgType::Pong,
                                    flags: 0,
                                    shm_offset: None,
                                    payload: b"{\"status\": \"ok\", \"engine\": \"balo-rust-tokio\"}".to_vec(),
                                };
                                let _ = tx_out.send(pong);
                            }
                            IpcMsgType::UserQuery => {
                                if let Ok(query_str) = String::from_utf8(packet.payload) {
                                    let sys_prompt = "You are Balo, the BalonixOS hybrid system assistant.";
                                    match react_clone.execute_loop(sys_prompt, &query_str).await {
                                        Ok(res) => {
                                            if let Ok(resp_pkt) = IpcPacket::new_json(IpcMsgType::DisclaimerCard, &res) {
                                                let _ = tx_out.send(resp_pkt);
                                            }
                                        }
                                        Err(e) => {
                                            let err_val = serde_json::json!({
                                                "error": e.to_string(),
                                                "success": false
                                            });
                                            if let Ok(err_pkt) = IpcPacket::new_json(IpcMsgType::ErrorResponse, &err_val) {
                                                let _ = tx_out.send(err_pkt);
                                            }
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    });
                }
                _ = tokio::signal::ctrl_c() => {
                    println!("\n🛑 Balo-Engine: Received shutdown signal. Terminating gracefully...");
                    break;
                }
            }
        }

        self.is_running.store(false, Ordering::Release);
        server_handle.abort();
        Ok(())
    }
}
