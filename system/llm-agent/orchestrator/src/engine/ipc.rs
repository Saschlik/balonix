//! Tokio Async Unix Domain Socket IPC Engine for BalonixOS Balo-Engine.
//!
//! Delivers ultra-low latency (< 5 ms IPC overhead) event routing between
//! Niri Compositor, Quickshell/Astal UI, and local LLM runtime workers.

use super::error::EngineError;
use super::react::ReActEngine;
use super::shm::SharedMemoryRing;
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{broadcast, mpsc};
use tokio::time::Duration;

static SOCK_STAGE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Returns the effective UID of the current process via `/proc/self` metadata (pure std::fs).
pub fn current_uid() -> Option<u32> {
    fs::metadata("/proc/self").ok().map(|m| m.uid())
}

/// Atomically binds a Unix domain socket inside a temporary `0o700` staging directory,
/// sets `0o600` on the socket, and renames it into `sock_path` so there is never a
/// world-accessible `0o755` window between `bind()` and `chmod()`.
pub fn bind_private_unix_listener(
    sock_path: &Path,
) -> std::io::Result<std::os::unix::net::UnixListener> {
    let parent = sock_path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;

    // Sweep stale `.bs_<dead_pid>_*` staging directories left behind by prior crashes.
    if let Ok(entries) = fs::read_dir(parent) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if let Some(rest) = name.strip_prefix(".bs_") {
                    if let Some(pid_str) = rest.split('_').next() {
                        if pid_str.parse::<u32>().is_ok()
                            && !Path::new(&format!("/proc/{}", pid_str)).exists()
                        {
                            let _ = fs::remove_dir_all(entry.path());
                        }
                    }
                }
            }
        }
    }

    let seq = SOCK_STAGE_SEQ.fetch_add(1, Ordering::Relaxed);
    let stage_dir = parent.join(format!(".bs_{}_{}", std::process::id(), seq));
    if stage_dir.exists() {
        let _ = fs::remove_dir_all(&stage_dir);
    }
    let mut builder = fs::DirBuilder::new();
    builder.mode(0o700);
    builder.create(&stage_dir)?;

    let stage_sock = stage_dir.join("s");
    let listener = match std::os::unix::net::UnixListener::bind(&stage_sock) {
        Ok(l) => l,
        Err(e) => {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(e);
        }
    };

    if let Err(e) = fs::set_permissions(&stage_sock, fs::Permissions::from_mode(0o600)) {
        drop(listener);
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(e);
    }

    if sock_path.exists() {
        if sock_path.is_dir() {
            let _ = fs::remove_dir_all(sock_path);
        } else {
            let _ = fs::remove_file(sock_path);
        }
    }

    if let Err(e) = fs::rename(&stage_sock, sock_path) {
        drop(listener);
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(e);
    }

    let _ = fs::remove_dir(&stage_dir);
    Ok(listener)
}

pub const IPC_MAGIC: u32 = 0x42414C4F; // 'BALO'
pub const IPC_MAX_FRAME_SIZE: usize = 16 * 1024 * 1024; // 16 MiB max payload cap (OOM defense)
pub const IPC_TIMEOUT: Duration = Duration::from_millis(4500);
pub const IPC_MAX_CONCURRENT_CLIENTS: usize = 64;

#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IpcMsgType {
    Ping = 0,
    Pong = 1,
    UserQuery = 2,
    StreamToken = 3,
    StageTransition = 4,
    DisclaimerCard = 5,
    ShmDescriptor = 6,
    NiriEvent = 7,
    AstalUiSync = 8,
    ApplyTransaction = 9,
    UndoLast = 10,
    ErrorResponse = 99,
}

impl TryFrom<u16> for IpcMsgType {
    type Error = EngineError;

    fn try_from(val: u16) -> Result<Self, Self::Error> {
        match val {
            0 => Ok(Self::Ping),
            1 => Ok(Self::Pong),
            2 => Ok(Self::UserQuery),
            3 => Ok(Self::StreamToken),
            4 => Ok(Self::StageTransition),
            5 => Ok(Self::DisclaimerCard),
            6 => Ok(Self::ShmDescriptor),
            7 => Ok(Self::NiriEvent),
            8 => Ok(Self::AstalUiSync),
            9 => Ok(Self::ApplyTransaction),
            10 => Ok(Self::UndoLast),
            99 => Ok(Self::ErrorResponse),
            other => Err(EngineError::Ipc(format!(
                "Unknown IPC message type ID: {}",
                other
            ))),
        }
    }
}

/// Binary framing header for sub-millisecond UDS packets:
/// [Magic: 4B][Type: 2B][Flags: 2B][PayloadLen: 4B][ShmOffset: 8B] = 20 Bytes Header
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct IpcFrameHeader {
    pub magic: u32,
    pub msg_type: u16,
    pub flags: u16,
    pub payload_len: u32,
    pub shm_offset: u64,
}

impl IpcFrameHeader {
    pub const SIZE: usize = 20;

    pub fn to_bytes(&self) -> [u8; Self::SIZE] {
        let mut buf = [0u8; Self::SIZE];
        buf[0..4].copy_from_slice(&self.magic.to_le_bytes());
        buf[4..6].copy_from_slice(&self.msg_type.to_le_bytes());
        buf[6..8].copy_from_slice(&self.flags.to_le_bytes());
        buf[8..12].copy_from_slice(&self.payload_len.to_le_bytes());
        buf[12..20].copy_from_slice(&self.shm_offset.to_le_bytes());
        buf
    }

    pub fn from_bytes(buf: &[u8]) -> Result<Self, EngineError> {
        if buf.len() < Self::SIZE {
            return Err(EngineError::Ipc(
                "Insufficient bytes for IpcFrameHeader".to_string(),
            ));
        }
        let magic = u32::from_le_bytes(buf[0..4].try_into().unwrap_or([0; 4]));
        if magic != IPC_MAGIC {
            return Err(EngineError::Ipc(format!(
                "Invalid IPC magic: 0x{:08X}",
                magic
            )));
        }
        let msg_type = u16::from_le_bytes(buf[4..6].try_into().unwrap_or([0; 2]));
        let flags = u16::from_le_bytes(buf[6..8].try_into().unwrap_or([0; 2]));
        let payload_len = u32::from_le_bytes(buf[8..12].try_into().unwrap_or([0; 4]));
        let shm_offset = u64::from_le_bytes(buf[12..20].try_into().unwrap_or([0; 8]));

        Ok(Self {
            magic,
            msg_type,
            flags,
            payload_len,
            shm_offset,
        })
    }
}

/// Fully typed IPC packet passed through asynchronous channels.
#[derive(Debug, Clone)]
pub struct IpcPacket {
    pub msg_type: IpcMsgType,
    pub flags: u16,
    pub shm_offset: Option<u64>,
    pub payload: Vec<u8>,
}

impl IpcPacket {
    pub fn new_json<T: Serialize>(msg_type: IpcMsgType, data: &T) -> Result<Self, EngineError> {
        let payload = serde_json::to_vec(data)?;
        Ok(Self {
            msg_type,
            flags: 0,
            shm_offset: None,
            payload,
        })
    }

    pub fn new_shm_reference(msg_type: IpcMsgType, shm_offset: u64, inline_hint: &[u8]) -> Self {
        Self {
            msg_type,
            flags: 1, // SHM bit enabled
            shm_offset: Some(shm_offset),
            payload: inline_hint.to_vec(),
        }
    }

    pub fn decode_json<T: for<'de> Deserialize<'de>>(&self) -> Result<T, EngineError> {
        serde_json::from_slice(&self.payload).map_err(EngineError::Json)
    }
}

pub struct AsyncIpcServer {
    socket_path: PathBuf,
    shm_ring: Option<Arc<SharedMemoryRing>>,
    is_running: Arc<AtomicBool>,
    semaphore: Arc<tokio::sync::Semaphore>,
    react_engine: Option<Arc<ReActEngine>>,
}

impl AsyncIpcServer {
    pub fn new(socket_path: PathBuf, shm_ring: Option<Arc<SharedMemoryRing>>) -> Self {
        Self {
            socket_path,
            shm_ring,
            is_running: Arc::new(AtomicBool::new(false)),
            semaphore: Arc::new(tokio::sync::Semaphore::new(IPC_MAX_CONCURRENT_CLIENTS)),
            react_engine: None,
        }
    }

    pub fn with_react(mut self, react: Arc<ReActEngine>) -> Self {
        self.react_engine = Some(react);
        self
    }

    pub fn semaphore(&self) -> Arc<tokio::sync::Semaphore> {
        self.semaphore.clone()
    }

    pub fn stop(&self) {
        self.is_running.store(false, Ordering::Release);
    }

    /// Resolves canonical socket path using `$XDG_RUNTIME_DIR/balonix-harness.sock`
    /// or fallback to `~/.local/state/balonix/balonix-harness.sock`.
    pub fn resolve_socket_path() -> PathBuf {
        if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
            if !dir.is_empty() && Path::new(&dir).exists() {
                return PathBuf::from(dir).join("balonix-harness.sock");
            }
        }
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        let fallback = PathBuf::from(home).join(".local/state/balonix");
        let _ = fs::create_dir_all(&fallback);
        let _ = fs::set_permissions(&fallback, fs::Permissions::from_mode(0o700));
        fallback.join("balonix-harness.sock")
    }

    /// Starts the asynchronous event loop on Tokio runtime with broadcast streaming support.
    pub async fn run_server(
        &self,
        tx_incoming: mpsc::Sender<IpcPacket>,
        tx_outgoing: broadcast::Sender<IpcPacket>,
    ) -> Result<(), EngineError> {
        // F-19: Socket-Pfad-Resilienz (sauberes Entfernen vor bind)
        if self.socket_path.exists() {
            if self.socket_path.is_dir() {
                fs::remove_dir_all(&self.socket_path).map_err(|e| {
                    EngineError::Ipc(format!(
                        "Failed to remove stale directory at socket path {}: {}",
                        self.socket_path.display(),
                        e
                    ))
                })?;
            } else {
                fs::remove_file(&self.socket_path).map_err(|e| {
                    EngineError::Ipc(format!(
                        "Failed to remove stale socket file at {}: {}",
                        self.socket_path.display(),
                        e
                    ))
                })?;
            }
        }

        // Bind via private 0o700 staging directory + 0o600 chmod + atomic rename (no 0755 race window).
        let std_listener = bind_private_unix_listener(&self.socket_path).map_err(|e| {
            EngineError::Ipc(format!(
                "Failed to bind Unix socket at {}: {}",
                self.socket_path.display(),
                e
            ))
        })?;
        std_listener.set_nonblocking(true).map_err(|e| {
            EngineError::Ipc(format!(
                "Failed to configure nonblocking mode on socket {}: {}",
                self.socket_path.display(),
                e
            ))
        })?;
        let listener = UnixListener::from_std(std_listener).map_err(|e| {
            EngineError::Ipc(format!(
                "Failed to register Unix socket {} with Tokio: {}",
                self.socket_path.display(),
                e
            ))
        })?;
        self.is_running.store(true, Ordering::Release);

        while self.is_running.load(Ordering::Acquire) {
            match listener.accept().await {
                Ok((mut stream, _addr)) => {
                    // SEC-GATE (INV-F04): Fail-closed peer credential validation
                    let ucred = match stream.peer_cred() {
                        Ok(cred) => cred,
                        Err(e) => {
                            eprintln!(
                                "Balo IPC: Unable to read peer credentials ({}); rejecting peer",
                                e
                            );
                            continue;
                        }
                    };
                    let Some(current_uid) = current_uid() else {
                        eprintln!("Balo IPC: Unable to determine current UID; rejecting peer");
                        continue;
                    };
                    if ucred.uid() != current_uid {
                        eprintln!(
                            "Balo IPC: Rejecting unauthorized client with UID {} (expected {})",
                            ucred.uid(),
                            current_uid
                        );
                        continue;
                    }

                    // F-16 & F-31: Concurrency Cap via Semaphore (max 64 concurrent connections)
                    let permit = match self.semaphore.clone().try_acquire_owned() {
                        Ok(p) => p,
                        Err(_) => {
                            eprintln!("Balo IPC: Concurrency cap ({}) reached, rejecting connection with ErrorResponse", IPC_MAX_CONCURRENT_CLIENTS);
                            let err_pkt = IpcPacket::new_json(
                                IpcMsgType::ErrorResponse,
                                &serde_json::json!({
                                    "error": "Server connection limit reached (max 64 concurrent clients)",
                                    "code": "CONCURRENCY_LIMIT"
                                }),
                            );
                            if let Ok(pkt) = err_pkt {
                                if let Ok((hdr, payload)) = Self::serialize_packet(&pkt, None) {
                                    let _ = tokio::time::timeout(
                                        Duration::from_millis(500),
                                        stream.write_all(&hdr.to_bytes()),
                                    )
                                    .await;
                                    let _ = tokio::time::timeout(
                                        Duration::from_millis(500),
                                        stream.write_all(&payload),
                                    )
                                    .await;
                                    let _ = stream.flush().await;
                                }
                            }
                            continue;
                        }
                    };

                    let tx = tx_incoming.clone();
                    let rx_broadcast = tx_outgoing.subscribe();
                    let shm = self.shm_ring.clone();
                    let react = self.react_engine.clone();

                    tokio::spawn(async move {
                        let _permit = permit;
                        if let Err(e) =
                            Self::handle_connection(stream, tx, rx_broadcast, shm, react).await
                        {
                            eprintln!("Balo IPC Client connection error: {}", e);
                        }
                    });
                }
                Err(e) => {
                    eprintln!("Balo IPC accept error: {}", e);
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
        }

        Ok(())
    }

    async fn handle_connection(
        stream: UnixStream,
        tx_incoming: mpsc::Sender<IpcPacket>,
        mut rx_broadcast: broadcast::Receiver<IpcPacket>,
        shm: Option<Arc<SharedMemoryRing>>,
        react_engine: Option<Arc<ReActEngine>>,
    ) -> Result<(), EngineError> {
        let (mut reader, mut writer) = stream.into_split();
        let (tx_unicast, mut rx_unicast) = mpsc::channel::<IpcPacket>(32);

        // F-18 & F-33: Decoupled Writer Task with RAII DropGuard against FD leaks
        struct AbortGuard(tokio::task::AbortHandle);
        impl Drop for AbortGuard {
            fn drop(&mut self) {
                self.0.abort();
            }
        }

        let shm_writer = shm.clone();
        let mut writer_task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    // Unicast direct responses (Ping/Pong, UserQuery/DisclaimerCard)
                    Some(pkt) = rx_unicast.recv() => {
                        let (hdr, payload) = Self::serialize_packet(&pkt, shm_writer.as_deref())?;
                        tokio::time::timeout(IPC_TIMEOUT, writer.write_all(&hdr.to_bytes()))
                            .await
                            .map_err(|_| EngineError::Timeout(IPC_TIMEOUT))??;
                        if !payload.is_empty() {
                            tokio::time::timeout(IPC_TIMEOUT, writer.write_all(&payload))
                                .await
                                .map_err(|_| EngineError::Timeout(IPC_TIMEOUT))??;
                        }
                        writer.flush().await?;
                    }
                    // Broadcast events (token streaming, UI sync)
                    recv_res = rx_broadcast.recv() => {
                        match recv_res {
                            Ok(pkt) => {
                                let (hdr, payload) = Self::serialize_packet(&pkt, shm_writer.as_deref())?;
                                tokio::time::timeout(IPC_TIMEOUT, writer.write_all(&hdr.to_bytes()))
                                    .await
                                    .map_err(|_| EngineError::Timeout(IPC_TIMEOUT))??;
                                if !payload.is_empty() {
                                    tokio::time::timeout(IPC_TIMEOUT, writer.write_all(&payload))
                                        .await
                                        .map_err(|_| EngineError::Timeout(IPC_TIMEOUT))??;
                                }
                                writer.flush().await?;
                            }
                            Err(broadcast::error::RecvError::Lagged(skipped)) => {
                                eprintln!("Balo IPC Client lagged behind, skipped {} frames", skipped);
                            }
                            Err(broadcast::error::RecvError::Closed) => {
                                break;
                            }
                        }
                    }
                }
            }
            Ok::<(), EngineError>(())
        });
        let _abort_guard = AbortGuard(writer_task.abort_handle());

        // Reader loop
        let mut hdr_buf = [0u8; IpcFrameHeader::SIZE];
        loop {
            tokio::select! {
                read_res = tokio::time::timeout(IPC_TIMEOUT, reader.read_exact(&mut hdr_buf)) => {
                    match read_res {
                        Ok(Ok(_)) => {
                            let hdr = IpcFrameHeader::from_bytes(&hdr_buf)?;
                            if hdr.payload_len as usize > IPC_MAX_FRAME_SIZE {
                                writer_task.abort();
                                return Err(EngineError::Ipc(format!(
                                    "Frame size ({} B) exceeds limit",
                                    hdr.payload_len
                                )));
                            }
                            let mut payload = vec![0u8; hdr.payload_len as usize];
                            tokio::time::timeout(IPC_TIMEOUT, reader.read_exact(&mut payload))
                                .await
                                .map_err(|_| EngineError::Timeout(IPC_TIMEOUT))??;

                            // F-08 & F-32 & F-25 & F-103: Read SHM slot and advance tail atomically.
                            // If shared memory payload reading fails (CRC32 mismatch, torn read, or eviction),
                            // do NOT fall back to passing the raw JSON stub downstream. Fail the frame explicitly.
                            if (hdr.flags & 1) != 0 {
                                if let Some(ref ring) = shm {
                                    match ring.read_slot_and_advance(hdr.shm_offset) {
                                        Ok((_slot_hdr, shm_payload)) => {
                                            payload = shm_payload;
                                        }
                                        Err(e) => {
                                            // F-103: Notify the client explicitly via ErrorResponse and keep the connection alive
                                            let err_pkt = IpcPacket::new_json(
                                                IpcMsgType::ErrorResponse,
                                                &serde_json::json!({
                                                    "error": format!("Failed to read shared memory payload at offset {}: {}", hdr.shm_offset, e),
                                                    "code": "SHM_PAYLOAD_CORRUPT"
                                                }),
                                            );
                                            if let Ok(pkt) = err_pkt {
                                                let _ = tx_unicast.send(pkt).await;
                                            }
                                            // Skip processing this frame and continue reading next frame without closing the connection
                                            continue;
                                        }
                                    }
                                } else {
                                    let err_pkt = IpcPacket::new_json(
                                        IpcMsgType::ErrorResponse,
                                        &serde_json::json!({
                                            "error": "Frame specified SHM flag but shared memory segment is not initialized",
                                            "code": "SHM_NOT_INITIALIZED"
                                        }),
                                    );
                                    if let Ok(pkt) = err_pkt {
                                        let _ = tx_unicast.send(pkt).await;
                                    }
                                    continue;
                                }
                            }

                            let msg_type = IpcMsgType::try_from(hdr.msg_type)?;

                            match msg_type {
                                IpcMsgType::Ping => {
                                    let pong = IpcPacket {
                                        msg_type: IpcMsgType::Pong,
                                        flags: 0,
                                        shm_offset: None,
                                        payload: b"{\"status\": \"ok\", \"engine\": \"balo-rust-tokio\"}".to_vec(),
                                    };
                                    let _ = tx_unicast.send(pong).await;
                                }
                                IpcMsgType::UserQuery => {
                                    if let Some(ref react) = react_engine {
                                        let react_clone = react.clone();
                                        let tx_reply = tx_unicast.clone();
                                        tokio::spawn(async move {
                                            if let Ok(query_str) = String::from_utf8(payload) {
                                                let sys_prompt = "You are Balo, the BalonixOS hybrid system assistant.";
                                                match react_clone.execute_loop(sys_prompt, &query_str).await {
                                                    Ok(res) => {
                                                        if let Ok(resp_pkt) = IpcPacket::new_json(IpcMsgType::DisclaimerCard, &res) {
                                                            let _ = tx_reply.send(resp_pkt).await;
                                                        }
                                                    }
                                                    Err(e) => {
                                                        let err_val = serde_json::json!({
                                                            "error": e.to_string(),
                                                            "success": false
                                                        });
                                                        if let Ok(err_pkt) = IpcPacket::new_json(IpcMsgType::ErrorResponse, &err_val) {
                                                            let _ = tx_reply.send(err_pkt).await;
                                                        }
                                                    }
                                                }
                                            }
                                        });
                                    }
                                }
                                other => {
                                    let packet = IpcPacket {
                                        msg_type: other,
                                        flags: hdr.flags,
                                        shm_offset: if (hdr.flags & 1) != 0 { Some(hdr.shm_offset) } else { None },
                                        payload,
                                    };
                                    tx_incoming.send(packet).await.map_err(|e| {
                                        EngineError::Channel(format!("Event channel closed: {}", e))
                                    })?;
                                }
                            }
                        }
                        Ok(Err(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                            break;
                        }
                        Ok(Err(e)) => {
                            writer_task.abort();
                            return Err(EngineError::Io(e));
                        }
                        Err(_) => {
                            writer_task.abort();
                            return Err(EngineError::Timeout(IPC_TIMEOUT));
                        }
                    }
                }
                _ = &mut writer_task => {
                    break;
                }
            }
        }

        writer_task.abort();
        Ok(())
    }

    fn serialize_packet(
        pkt: &IpcPacket,
        shm: Option<&SharedMemoryRing>,
    ) -> Result<(IpcFrameHeader, Vec<u8>), EngineError> {
        let mut flags = pkt.flags;
        let mut shm_offset = pkt.shm_offset.unwrap_or(0);
        let mut payload = pkt.payload.clone();

        // Zero-copy offload optimization: If payload exceeds 64 KiB and SHM is active, write to SHM
        if payload.len() > 64 * 1024 {
            if let Some(ring) = shm {
                if let Ok(off) = ring.write_slot(5, &payload) {
                    flags |= 1; // Mark SHM bit
                    shm_offset = off;
                    payload = format!("{{\"shm\": true, \"len\": {}}}", payload.len()).into_bytes();
                }
            }
        }

        let hdr = IpcFrameHeader {
            magic: IPC_MAGIC,
            msg_type: pkt.msg_type as u16,
            flags,
            payload_len: payload.len() as u32,
            shm_offset,
        };

        Ok((hdr, payload))
    }
}
