//! Tool-Calling Harnesse & OS Subsystem Bridges for BalonixOS Balo-Engine.
//!
//! Bridges Niri Wayland Compositor, Quickshell/Astal GTK4 UI, Local LLM Inferenz-Server,
//! and Level-2 OS Talents under strict Neuro-Symbolic Safety verification.

use super::error::EngineError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::future::Future;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UnixStream};

/// Output produced by a tool execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolOutput {
    pub success: bool,
    pub title: String,
    pub summary: String,
    pub data: Value,
    pub requires_undo_point: bool,
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Fundamental trait for developer-compiled OS Talents and Bridges.
pub trait ToolHarness: Send + Sync {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn execute<'a>(&'a self, params: Value) -> BoxFuture<'a, Result<ToolOutput, EngineError>>;
}

// ─────────────────────────────────────────────────────────────────────────────
// 1. NIRI COMPOSITOR IPC BRIDGE
// ─────────────────────────────────────────────────────────────────────────────

pub struct NiriBridge {
    socket_path: Option<String>,
}

impl NiriBridge {
    pub fn new() -> Self {
        let sock = std::env::var("NIRI_SOCKET").ok().or_else(|| {
            let uid = std::fs::metadata("/proc/self")
                .map(|m| {
                    use std::os::unix::fs::MetadataExt;
                    m.uid()
                })
                .unwrap_or(1000);
            let run_dir = format!("/run/user/{}", uid);
            if let Ok(entries) = std::fs::read_dir(&run_dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with("niri.") && name.ends_with(".sock") {
                        return Some(format!("{}/{}", run_dir, name));
                    }
                }
            }
            None
        });
        Self { socket_path: sock }
    }

    pub async fn send_niri_action(&self, action_json: Value) -> Result<Value, EngineError> {
        let sock_path = self.socket_path.as_deref().ok_or_else(|| {
            EngineError::Niri("Niri IPC socket not found in runtime directory".to_string())
        })?;

        let mut stream = UnixStream::connect(sock_path)
            .await
            .map_err(|e| EngineError::Niri(format!("Failed to connect to Niri socket: {}", e)))?;

        let payload = serde_json::to_vec(&action_json)?;
        stream.write_all(&payload).await.map_err(EngineError::Io)?;
        stream.shutdown().await.map_err(EngineError::Io)?;

        let mut resp_buf = Vec::new();
        tokio::io::AsyncReadExt::take(&mut stream, 4 * 1024 * 1024)
            .read_to_end(&mut resp_buf)
            .await
            .map_err(EngineError::Io)?;

        if resp_buf.is_empty() {
            return Ok(json!({ "status": "ok" }));
        }

        serde_json::from_slice(&resp_buf).map_err(EngineError::Json)
    }
}

impl Default for NiriBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolHarness for NiriBridge {
    fn name(&self) -> &'static str {
        "niri_window_action"
    }

    fn description(&self) -> &'static str {
        "Manages Niri Wayland window layout, focus, column widths, and workspaces."
    }

    fn execute<'a>(&'a self, params: Value) -> BoxFuture<'a, Result<ToolOutput, EngineError>> {
        Box::pin(async move {
            let action = params
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("query");
            let resp = match action {
                "focus" => {
                    let app_id = params.get("app_id").and_then(|v| v.as_str()).unwrap_or("");
                    self.send_niri_action(
                        json!({ "Action": { "FocusWindow": { "app_id": app_id } } }),
                    )
                    .await?
                }
                "close" => {
                    self.send_niri_action(json!({ "Action": "CloseWindow" }))
                        .await?
                }
                "tile" => {
                    self.send_niri_action(json!({ "Action": { "SetWindowHeight": "toggle" } }))
                        .await?
                }
                _ => self.send_niri_action(json!("Windows")).await?,
            };

            Ok(ToolOutput {
                success: true,
                title: format!("Niri Action: {}", action),
                summary: format!("Executed Niri action: {}", action),
                data: resp,
                requires_undo_point: false,
            })
        })
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 2. QUICKSHELL / ASTAL UI BRIDGE
// ─────────────────────────────────────────────────────────────────────────────

pub struct AstalUiBridge {
    runtime_dir: String,
}

impl AstalUiBridge {
    pub fn new() -> Self {
        let uid = std::fs::metadata("/proc/self")
            .map(|m| {
                use std::os::unix::fs::MetadataExt;
                m.uid()
            })
            .unwrap_or(1000);
        Self {
            runtime_dir: format!("/run/user/{}", uid),
        }
    }

    pub async fn notify_ui(
        &self,
        toast_title: &str,
        toast_message: &str,
    ) -> Result<(), EngineError> {
        let sock = format!("{}/astal-balonix.sock", self.runtime_dir);
        if !std::path::Path::new(&sock).exists() {
            // Astal UI may use main harness socket; skip if dedicated UI socket is absent
            return Ok(());
        }

        if let Ok(mut stream) = UnixStream::connect(&sock).await {
            let msg = json!({
                "type": "toast",
                "title": toast_title,
                "message": toast_message,
                "no_borders": true
            });
            let _ = stream.write_all(&serde_json::to_vec(&msg)?).await;
        }

        Ok(())
    }
}

impl Default for AstalUiBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolHarness for AstalUiBridge {
    fn name(&self) -> &'static str {
        "astal_ui_bridge"
    }

    fn description(&self) -> &'static str {
        "Controls Astal GTK4 / Quickshell dynamic island, pillbar states, and disclaimer cards without borders."
    }

    fn execute<'a>(&'a self, params: Value) -> BoxFuture<'a, Result<ToolOutput, EngineError>> {
        Box::pin(async move {
            let title = params
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("Balonix");
            let message = params.get("message").and_then(|v| v.as_str()).unwrap_or("");
            self.notify_ui(title, message).await?;

            Ok(ToolOutput {
                success: true,
                title: title.to_string(),
                summary: message.to_string(),
                data: json!({ "displayed": true, "border_width": 0 }),
                requires_undo_point: false,
            })
        })
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 3. LOCAL LLM INFERENCE CLIENT BRIDGE (Gemma 4 E2B & EmbeddingGemma 2)
// ─────────────────────────────────────────────────────────────────────────────

pub struct LocalLlmBridge {
    server_host: String,
    server_port: u16,
}

impl LocalLlmBridge {
    pub fn new(port: u16) -> Self {
        Self {
            server_host: "127.0.0.1".to_string(),
            server_port: port,
        }
    }

    pub async fn complete_prompt(
        &self,
        prompt: &str,
        max_tokens: u32,
    ) -> Result<String, EngineError> {
        let addr = format!("{}:{}", self.server_host, self.server_port);
        let mut stream = TcpStream::connect(&addr).await.map_err(|e| {
            EngineError::Llm(format!(
                "Could not connect to llama-server at {}: {}",
                addr, e
            ))
        })?;

        let body = json!({
            "prompt": prompt,
            "n_predict": max_tokens,
            "temperature": 0.2,
            "stop": ["<end_of_turn>", "\nObservation:", "Observation:"]
        });
        let body_str = serde_json::to_string(&body)?;

        let request = format!(
            "POST /completion HTTP/1.1\r\n\
             Host: {}\r\n\
             Content-Type: application/json\r\n\
             Content-Length: {}\r\n\
             Connection: close\r\n\r\n\
             {}",
            addr,
            body_str.len(),
            body_str
        );

        stream
            .write_all(request.as_bytes())
            .await
            .map_err(EngineError::Io)?;

        let mut resp = Vec::new();
        tokio::io::AsyncReadExt::take(&mut stream, 8 * 1024 * 1024)
            .read_to_end(&mut resp)
            .await
            .map_err(EngineError::Io)?;

        let resp_str = String::from_utf8_lossy(&resp);
        if let Some(json_start) = resp_str.find("\r\n\r\n") {
            let json_body = &resp_str[json_start + 4..];
            if let Ok(v) = serde_json::from_str::<Value>(json_body) {
                if let Some(content) = v.get("content").and_then(|c| c.as_str()) {
                    return Ok(content.to_string());
                }
            }
        }

        Ok(resp_str.to_string())
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 4. SECURE FILE I/O WITH O_NOFOLLOW (ADR-0016)
// ─────────────────────────────────────────────────────────────────────────────

pub struct SecureFileHarness;

impl SecureFileHarness {
    /// Opens and reads a file with strict O_NOFOLLOW protection.
    /// If the path is a symlink, the kernel refuses to follow it and returns ELOOP.
    pub fn secure_read(path: &Path) -> Result<String, EngineError> {
        Self::assert_no_symlink(path)?;

        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        options.custom_flags(libc::O_NOFOLLOW);

        let mut file = options.open(path).map_err(|e| {
            if e.raw_os_error() == Some(libc::ELOOP) {
                EngineError::Safety(format!(
                    "O_NOFOLLOW blocked symlink dereference on '{}'",
                    path.display()
                ))
            } else {
                EngineError::Io(e)
            }
        })?;

        use std::io::Read;
        let mut content = String::new();
        file.read_to_string(&mut content)?;
        Ok(content)
    }

    /// Writes content to a file with strict O_NOFOLLOW protection (preserves F-90/F-104 umask mode).
    pub fn secure_write(path: &Path, content: &str) -> Result<(), EngineError> {
        Self::secure_write_inner(path, content, None, false)
    }

    /// Writes content to a file with strict `O_NOFOLLOW` on both leaf and immediate parent
    /// directory and forces mode `0o600` on newly created files (INV-P06 / INV-P07).
    pub fn secure_write_private(path: &Path, content: &str) -> Result<(), EngineError> {
        Self::secure_write_inner(path, content, Some(0o600), true)
    }

    fn is_undo_stack_path(p: &Path) -> bool {
        let comps: Vec<String> = p
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect();
        comps
            .windows(2)
            .any(|w| (w[0] == "state" || w[0] == "balonix") && w[1] == "undo_stack")
    }

    fn secure_write_inner(
        path: &Path,
        content: &str,
        new_file_mode: Option<u32>,
        nofollow_parent: bool,
    ) -> Result<(), EngineError> {
        Self::assert_no_symlink(path)?;

        // F-69 / F-82: The undo stack is engine-internal state; tools must never write into it.
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let dir_flags = libc::O_DIRECTORY
            | libc::O_CLOEXEC
            | if nofollow_parent { libc::O_NOFOLLOW } else { 0 };
        let parent_fd = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(dir_flags)
            .open(parent)
            .map_err(|e| {
                if e.raw_os_error() == Some(libc::ELOOP) {
                    EngineError::Safety(format!(
                        "O_NOFOLLOW blocked symlink parent directory on '{}'",
                        parent.display()
                    ))
                } else {
                    EngineError::Io(e)
                }
            })?;
        // Verify the kernel-resolved true parent path via /proc/self/fd (pure safe Rust).
        let resolved_parent =
            crate::harness::layer5_safety::state_io::resolve_dir_fd_path(&parent_fd)
                .map_err(EngineError::Io)?;
        let resolved_str = resolved_parent.to_string_lossy();
        if Self::is_undo_stack_path(path)
            || Self::is_undo_stack_path(&resolved_parent)
            || crate::harness::layer5_safety::SafetyCage::classify_path_zone(&resolved_str)
                == crate::harness::layer5_safety::SafetyZone::BlackForbidden
            || crate::harness::layer5_safety::SafetyCage::is_sensitive_user_path(&resolved_str)
        {
            return Err(EngineError::Safety(format!(
                "Blocked write: '{}' resolves into a protected zone.",
                path.display()
            )));
        }

        // F-90: Query existing file attributes (mode, uid, gid) so atomic rename preserves exact permissions
        let orig_attr = std::fs::symlink_metadata(path).ok().map(|m| {
            use std::os::unix::fs::MetadataExt;
            (m.mode(), m.uid(), m.gid(), m.nlink())
        });

        // F-64: Reject writes directly targeting a multi-link file before doing anything
        if let Some((_, _, _, nlink)) = orig_attr {
            if nlink > 1 {
                return Err(EngineError::Safety(format!(
                    "Blocked write: '{}' has {} hardlinks (possible alias of a protected file).",
                    path.display(),
                    nlink
                )));
            }
        }

        static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let base_mode = new_file_mode.unwrap_or_else(|| {
            if content.starts_with("#!") {
                0o777
            } else {
                0o666
            }
        });

        use std::os::unix::fs::OpenOptionsExt;
        let mut file = None;
        let mut tmp_path = std::path::PathBuf::new();

        for attempt in 0..16 {
            let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            tmp_path = parent.join(format!(
                ".tmp_balonix_{}_{}_{}",
                std::process::id(),
                seq,
                nanos
            ));

            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            options.custom_flags(libc::O_NOFOLLOW);
            options.mode(base_mode);

            match options.open(&tmp_path) {
                Ok(f) => {
                    file = Some(f);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempt < 15 => {
                    continue;
                }
                Err(e) if e.raw_os_error() == Some(libc::ELOOP) => {
                    return Err(EngineError::Safety(format!(
                        "O_NOFOLLOW blocked symlink write on temporary file '{}'",
                        tmp_path.display()
                    )));
                }
                Err(e) => return Err(EngineError::Io(e)),
            }
        }

        let mut file = file.ok_or_else(|| {
            EngineError::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "Failed to create unique temporary file after 16 attempts",
            ))
        })?;

        use std::io::Write;
        if let Err(e) = file
            .write_all(content.as_bytes())
            .and_then(|_| file.sync_all())
        {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(EngineError::Io(e));
        }

        drop(file);

        // F-90 / F-104: Restore permissions & ownership before atomic rename via std::os::unix::fs.
        // Order: set ownership with `lchown` (symlink-safe), then restore exact mode on the
        // private temporary file immediately before atomic rename.
        if let Some((mode, uid, gid, _)) = orig_attr {
            use std::os::unix::fs::{lchown, PermissionsExt};
            let _ = lchown(&tmp_path, Some(uid), Some(gid));
            let _ = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(mode));
        }

        // Atomic replacement: rename tmp_path over path
        if let Err(e) = std::fs::rename(&tmp_path, path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(EngineError::Io(e));
        }

        Self::cleanup_stale_temps(parent);

        Ok(())
    }

    /// Removes abandoned `.tmp_balonix_<pid>_*` staging files left behind by crashed writers.
    fn cleanup_stale_temps(dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            let Some(rest) = name_str.strip_prefix(".tmp_balonix_") else {
                continue;
            };
            let Some(pid_str) = rest.split('_').next() else {
                continue;
            };
            if pid_str.parse::<u32>().is_ok() && !Path::new(&format!("/proc/{}", pid_str)).exists()
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    /// Verifies via lstat (symlink_metadata) that the target itself and all parent components are not symlinks.
    /// Operates without `path.exists()` to prevent dangling symlink bypasses.
    pub fn assert_no_symlink(path: &Path) -> Result<(), EngineError> {
        // 1. Direct lstat on target path itself (catches existing and dangling symlinks)
        match std::fs::symlink_metadata(path) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(EngineError::Safety(format!(
                        "Security policy violation: Path '{}' is a symbolic link (O_NOFOLLOW enforced).",
                        path.display()
                    )));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // File does not exist yet (permissible for write), continue to inspect ancestors
            }
            Err(e) => return Err(EngineError::Io(e)),
        }

        // 2. Check intermediate symlinks: ensure no ancestor redirects into a forbidden zone
        let mut curr = path.parent();
        while let Some(parent) = curr {
            if let Ok(meta) = std::fs::symlink_metadata(parent) {
                if meta.file_type().is_symlink() {
                    if let Ok(canonical) = parent.canonicalize() {
                        let canon_comps: Vec<String> = canonical
                            .components()
                            .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
                            .collect();
                        if canon_comps
                            .windows(2)
                            .any(|w| (w[0] == "state" || w[0] == "balonix") && w[1] == "undo_stack")
                        {
                            return Err(EngineError::Safety(format!(
                                "Security policy violation: Intermediate symlink '{}' redirects into protected undo store '{}'.",
                                parent.display(), canonical.display()
                            )));
                        }
                        for comp in canonical.components() {
                            let c_str = comp.as_os_str().to_string_lossy().to_lowercase();
                            let c_clean = c_str.trim_end_matches('.').trim();
                            if c_clean == "platform"
                                || c_clean == "level0-secrets"
                                || c_clean == ".ssh"
                                || c_clean == ".gnupg"
                                || c_clean == ".password-store"
                                || c_clean.ends_with(".age")
                            {
                                return Err(EngineError::Safety(format!(
                                    "Security policy violation: Intermediate symlink '{}' redirects into forbidden zone '{}'.",
                                    parent.display(), canonical.display()
                                )));
                            }
                        }
                    }
                }
            }
            curr = parent.parent();
        }

        Ok(())
    }
}

pub struct FileIoBridge;

impl FileIoBridge {
    pub fn new() -> Self {
        Self
    }
}

impl Default for FileIoBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolHarness for FileIoBridge {
    fn name(&self) -> &'static str {
        "file_io"
    }

    fn description(&self) -> &'static str {
        "Securely reads or writes desktop files with strict O_NOFOLLOW symlink rejection."
    }

    fn execute<'a>(&'a self, params: Value) -> BoxFuture<'a, Result<ToolOutput, EngineError>> {
        Box::pin(async move {
            let action = params
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("read");
            let path_str = match params.get("path").and_then(|v| v.as_str()) {
                Some(p) => p,
                // F-70: undo restores the last transaction and needs no path.
                None if action == "undo" => "",
                None => {
                    return Err(EngineError::ReAct(
                        "Missing 'path' parameter for file_io".to_string(),
                    ))
                }
            };

            let home = crate::harness::layer8_ipc::HarnessIpcController::resolve_home_dir();
            match action {
                "read" => {
                    let resolved =
                        crate::harness::layer5_safety::SafetyCage::resolve_safe_user_path(
                            &home, path_str, true,
                        )
                        .map_err(EngineError::Safety)?;
                    let content = SecureFileHarness::secure_read(&resolved)?;
                    Ok(ToolOutput {
                        success: true,
                        title: format!("Read File: {}", path_str),
                        summary: format!("Read {} bytes from {}", content.len(), path_str),
                        data: json!({ "content": content, "size": content.len() }),
                        requires_undo_point: false,
                    })
                }
                "write" => {
                    use crate::harness::layer5_safety::SafetyCage;
                    let content = params.get("content").and_then(|v| v.as_str()).unwrap_or("");
                    let resolved = SafetyCage::resolve_safe_user_path(&home, path_str, false)
                        .map_err(EngineError::Safety)?;
                    let expanded = SafetyCage::expand_user_path_lexical(&home, path_str);
                    if SafetyCage::is_forbidden_user_write_target(
                        &home,
                        &resolved.to_string_lossy(),
                    ) || SafetyCage::has_symlink_ancestor_under(&home, &expanded)
                    {
                        return Err(EngineError::Safety(format!(
                            "Blocked write: '{}' lies outside the allowed user write-fence.",
                            path_str
                        )));
                    }
                    let undo_mgr = crate::harness::layer5_safety::ZeroCostUndoManager::new(&home);
                    // Immer ein Undo-Punkt: bestehende Dateien werden gesnapshottet,
                    // neu angelegte als "created" gemerkt (Undo löscht sie wieder).
                    let exists_non_symlink = match std::fs::symlink_metadata(&resolved) {
                        Ok(m) if m.file_type().is_symlink() => {
                            return Err(EngineError::Safety(format!(
                                "Blocked write: '{}' is a symbolic link.",
                                path_str
                            )));
                        }
                        Ok(_) => true,
                        Err(_) => false,
                    };
                    if exists_non_symlink {
                        undo_mgr
                            .create_snapshot(
                                &format!(
                                    "Pre-write snapshot before file_io write on {}",
                                    resolved.display()
                                ),
                                std::slice::from_ref(&resolved),
                            )
                            .map_err(|e| {
                                EngineError::Safety(format!(
                                    "Pre-write safety snapshot failed: {}",
                                    e
                                ))
                            })?;
                    } else {
                        undo_mgr
                            .record_created_paths(
                                &format!(
                                    "Pre-write marker for new file_io file {}",
                                    resolved.display()
                                ),
                                std::slice::from_ref(&resolved),
                            )
                            .map_err(|e| {
                                EngineError::Safety(format!(
                                    "Pre-write safety marker failed: {}",
                                    e
                                ))
                            })?;
                    }
                    SecureFileHarness::secure_write_private(&resolved, content)?;
                    Ok(ToolOutput {
                        success: true,
                        title: format!("Write File: {}", path_str),
                        summary: format!("Wrote {} bytes to {}", content.len(), path_str),
                        data: json!({ "written": true, "size": content.len() }),
                        requires_undo_point: true,
                    })
                }
                "undo" => {
                    let home = crate::harness::layer8_ipc::HarnessIpcController::resolve_home_dir();
                    let undo_mgr = crate::harness::layer5_safety::ZeroCostUndoManager::new(&home);
                    let tx = undo_mgr.undo_last().map_err(|e| {
                        EngineError::Safety(format!("Undo restoration failed: {}", e))
                    })?;
                    Ok(ToolOutput {
                        success: true,
                        title: "Revert File Change".to_string(),
                        summary: format!(
                            "Restored transaction '{}' ({} files reverted)",
                            tx.tx_id,
                            tx.files.len()
                        ),
                        data: json!({ "transaction": tx.tx_id, "summary": tx.summary, "files_reverted": tx.files.len() }),
                        requires_undo_point: false,
                    })
                }
                other => Err(EngineError::ReAct(format!(
                    "Unsupported file_io action: {}",
                    other
                ))),
            }
        })
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 5. UNDO HARNESS
// ─────────────────────────────────────────────────────────────────────────────

pub struct UndoBridge;

impl UndoBridge {
    pub fn new() -> Self {
        Self
    }
}

impl Default for UndoBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolHarness for UndoBridge {
    fn name(&self) -> &'static str {
        "undo_last"
    }

    fn description(&self) -> &'static str {
        "Reverts the most recent file change transaction performed by the orchestrator."
    }

    fn execute<'a>(&'a self, _params: Value) -> BoxFuture<'a, Result<ToolOutput, EngineError>> {
        Box::pin(async move {
            let home = crate::harness::layer8_ipc::HarnessIpcController::resolve_home_dir();
            let undo_mgr = crate::harness::layer5_safety::ZeroCostUndoManager::new(&home);
            let tx = undo_mgr
                .undo_last()
                .map_err(|e| EngineError::Safety(format!("Undo restoration failed: {}", e)))?;

            Ok(ToolOutput {
                success: true,
                title: "Revert File Change".to_string(),
                summary: format!(
                    "Restored transaction '{}' ({} files reverted)",
                    tx.tx_id,
                    tx.files.len()
                ),
                data: json!({ "transaction": tx.tx_id, "summary": tx.summary, "files_reverted": tx.files.len() }),
                requires_undo_point: false,
            })
        })
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 6. CENTRAL TOOL REGISTRY
// ─────────────────────────────────────────────────────────────────────────────

pub struct ToolRegistry {
    tools: HashMap<String, Arc<dyn ToolHarness>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        let mut reg = Self {
            tools: HashMap::new(),
        };

        reg.register(Arc::new(NiriBridge::new()));
        reg.register(Arc::new(AstalUiBridge::new()));
        reg.register(Arc::new(FileIoBridge::new()));
        reg.register(Arc::new(UndoBridge::new()));

        reg
    }

    pub fn register(&mut self, tool: Arc<dyn ToolHarness>) {
        self.tools.insert(tool.name().to_string(), tool);
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn ToolHarness>> {
        self.tools.get(name).cloned()
    }

    pub fn list_tools(&self) -> Vec<(&'static str, &'static str)> {
        self.tools
            .values()
            .map(|t| (t.name(), t.description()))
            .collect()
    }
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}
