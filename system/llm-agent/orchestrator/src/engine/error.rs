use thiserror::Error;

/// Granular error types for the BalonixOS Balo-Engine.
/// Strictly eliminates `panic!` and `unwrap()` in production paths.
#[derive(Debug, Error)]
pub enum EngineError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Zero-copy shared memory error: {0}")]
    Shm(String),

    #[error("IPC communication error: {0}")]
    Ipc(String),

    #[error("Niri Wayland IPC error: {0}")]
    Niri(String),

    #[error("Quickshell/Astal UI bridge error: {0}")]
    Astal(String),

    #[error("Local LLM inference error: {0}")]
    Llm(String),

    #[error("Safety cage boundary violation: {0}")]
    Safety(String),

    #[error("ReAct loop execution error: {0}")]
    ReAct(String),

    #[error("Serialization/Deserialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Operation timed out after {0:?}")]
    Timeout(std::time::Duration),

    #[error("Channel communication failed: {0}")]
    Channel(String),
}
