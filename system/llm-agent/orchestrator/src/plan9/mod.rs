//! Plan-9-inspirierte OS-Daemons für BalonixOS (ADR-0022).
//!
//! - `plumber`: 3-stufiger semantischer Universal-Router (`$XDG_RUNTIME_DIR/balo-plumber.sock`)
//! - `factotum`: 100 % deterministischer Zero-Trust-Key-Broker (`$XDG_RUNTIME_DIR/balo-factotum.sock`)
//! - `venti`: Inhaltsadressierte semantische Zeitmaschine (`$XDG_RUNTIME_DIR/balo-venti.sock`)

pub mod crypto;
pub mod factotum;
pub mod plumber;
pub mod venti;

use crate::engine::ipc::{bind_private_unix_listener, current_uid};
use crate::harness::layer5_safety::SafetyZone;
use crate::harness::layer6_talents::TalentDescriptor;
use crate::harness::{get_user_runtime_dir, layer8_ipc::HarnessIpcController};
use serde::{Deserialize, Serialize};
use std::fs;
use std::future::Future;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader as TokioBufReader};
use tokio::net::{UnixListener, UnixStream};

const SOCKET_CLIENT_TIMEOUT: Duration = Duration::from_secs(3);
pub const MAX_JSONL_LINE_BYTES: usize = 128 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeerIdentity {
    pub uid: u32,
    pub gid: u32,
    pub pid: Option<i32>,
    pub exe_path: Option<String>,
    pub comm: Option<String>,
}

/// Inspects kernel `SO_PEERCRED` and `/proc/<pid>/{exe,comm}` on a connected Unix stream
/// and enforces same-UID peer authentication.
pub fn inspect_peer(stream: &UnixStream) -> Result<PeerIdentity, String> {
    let cred = stream
        .peer_cred()
        .map_err(|e| format!("SO_PEERCRED fehlgeschlagen: {}", e))?;
    let expected_uid = current_uid().ok_or_else(|| "Eigene UID nicht ermittelbar.".to_string())?;
    if cred.uid() != expected_uid {
        return Err(format!(
            "Fremde UID {} abgewiesen (erwartet {}).",
            cred.uid(),
            expected_uid
        ));
    }

    let pid = cred.pid();
    let (exe_path, comm) = if let Some(p) = pid {
        let exe = fs::canonicalize(format!("/proc/{}/exe", p))
            .ok()
            .map(|path| path.to_string_lossy().to_string());
        let comm = fs::read_to_string(format!("/proc/{}/comm", p))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        (exe, comm)
    } else {
        (None, None)
    };

    Ok(PeerIdentity {
        uid: cred.uid(),
        gid: cred.gid(),
        pid,
        exe_path,
        comm,
    })
}

/// Resolves a private runtime socket path (`$XDG_RUNTIME_DIR/<name>.sock` with `0o700` fallback).
pub fn resolve_socket_path(home_dir: &str, name: &str) -> PathBuf {
    let runtime_dir = get_user_runtime_dir();
    if Path::new(&runtime_dir).is_dir() {
        return PathBuf::from(runtime_dir).join(format!("{}.sock", name));
    }
    let fallback_dir = PathBuf::from(home_dir).join(".local/state/balonix");
    let _ = fs::create_dir_all(&fallback_dir);
    let _ = fs::set_permissions(&fallback_dir, fs::Permissions::from_mode(0o700));
    fallback_dir.join(format!("{}.sock", name))
}

/// Cosine similarity between two embedding vectors (`0.0` on mismatch or zero norm).
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0f64;
    let mut na = 0.0f64;
    let mut nb = 0.0f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let xf = x as f64;
        let yf = y as f64;
        dot += xf * yf;
        na += xf * xf;
        nb += yf * yf;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom <= 1e-12 {
        0.0
    } else {
        (dot / denom) as f32
    }
}

/// Runs a private (`0o600`), same-UID-authenticated JSONL Unix domain socket server.
pub async fn serve_private_jsonl_socket<F, Fut>(
    sock_path: &Path,
    max_line_bytes: usize,
    handler: F,
) -> Result<(), String>
where
    F: Fn(PeerIdentity, serde_json::Value) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = serde_json::Value> + Send,
{
    let std_listener = bind_private_unix_listener(sock_path)
        .map_err(|e| format!("Socket {} nicht bindbar: {}", sock_path.display(), e))?;
    std_listener
        .set_nonblocking(true)
        .map_err(|e| format!("set_nonblocking fehlgeschlagen: {}", e))?;
    let listener = UnixListener::from_std(std_listener)
        .map_err(|e| format!("Tokio UnixListener fehlgeschlagen: {}", e))?;

    let handler = Arc::new(handler);
    let limit = max_line_bytes.max(1024);

    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                break;
            }
            accepted = listener.accept() => {
                let (stream, _) = match accepted {
                    Ok(pair) => pair,
                    Err(e) => {
                        eprintln!("Socket-Accept-Fehler: {}", e);
                        continue;
                    }
                };
                let handler_ref = Arc::clone(&handler);
                tokio::spawn(async move {
                    handle_jsonl_client(stream, limit, handler_ref).await;
                });
            }
        }
    }

    let _ = fs::remove_file(sock_path);
    Ok(())
}

async fn handle_jsonl_client<F, Fut>(mut stream: UnixStream, limit: usize, handler: Arc<F>)
where
    F: Fn(PeerIdentity, serde_json::Value) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = serde_json::Value> + Send,
{
    let peer = match inspect_peer(&stream) {
        Ok(p) => p,
        Err(reason) => {
            let err = serde_json::json!({ "ok": false, "error": reason });
            let _ = stream.write_all(format!("{}\n", err).as_bytes()).await;
            return;
        }
    };

    let (reader_half, mut writer_half) = stream.split();
    let mut limited = reader_half.take((limit + 1) as u64);
    let mut buf_reader = TokioBufReader::new(&mut limited);
    let mut line = String::new();

    match buf_reader.read_line(&mut line).await {
        Ok(0) => return,
        Ok(n) if n > limit => {
            let err = serde_json::json!({
                "ok": false,
                "error": format!("Anfrage überschreitet das Limit von {} Bytes.", limit)
            });
            let _ = writer_half.write_all(format!("{}\n", err).as_bytes()).await;
            return;
        }
        Ok(_) => {}
        Err(e) => {
            let err = serde_json::json!({ "ok": false, "error": format!("Lesefehler: {}", e) });
            let _ = writer_half.write_all(format!("{}\n", err).as_bytes()).await;
            return;
        }
    }

    let req: serde_json::Value = match serde_json::from_str(line.trim()) {
        Ok(v) => v,
        Err(e) => {
            let err =
                serde_json::json!({ "ok": false, "error": format!("Ungültiges JSON: {}", e) });
            let _ = writer_half.write_all(format!("{}\n", err).as_bytes()).await;
            return;
        }
    };

    let resp = handler(peer, req).await;
    if let Ok(serialized) = serde_json::to_string(&resp) {
        let _ = writer_half
            .write_all(format!("{}\n", serialized).as_bytes())
            .await;
        let _ = writer_half.flush().await;
    }
}

/// Sends a single JSONL request to a local Plan 9 Unix socket and parses the response.
pub fn send_jsonl_request(
    sock_path: &Path,
    request: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let mut stream = std::os::unix::net::UnixStream::connect(sock_path)
        .map_err(|e| format!("Socket {} nicht erreichbar: {}", sock_path.display(), e))?;
    let _ = stream.set_read_timeout(Some(SOCKET_CLIENT_TIMEOUT));
    let _ = stream.set_write_timeout(Some(SOCKET_CLIENT_TIMEOUT));

    let payload = serde_json::to_string(request)
        .map_err(|e| format!("JSON-Serialisierung fehlgeschlagen: {}", e))?;
    stream
        .write_all(format!("{}\n", payload).as_bytes())
        .map_err(|e| format!("Socket-Schreibfehler: {}", e))?;
    stream
        .flush()
        .map_err(|e| format!("Socket-Flush-Fehler: {}", e))?;

    let mut reader = BufReader::new(stream.take((MAX_JSONL_LINE_BYTES + 1) as u64));
    let mut resp_line = String::new();
    let n = reader
        .read_line(&mut resp_line)
        .map_err(|e| format!("Socket-Antwortfehler: {}", e))?;
    if n == 0 {
        return Err("Leere Antwort vom Daemon.".to_string());
    }
    serde_json::from_str(resp_line.trim()).map_err(|e| format!("Ungültige Daemon-Antwort: {}", e))
}

/// Talent descriptors exposed to Balo's LLM catalog (ADR-0015: functional descriptions, empty keyword lists).
pub fn plan9_talents() -> Vec<TalentDescriptor> {
    vec![
        TalentDescriptor {
            id: "plan9_plumber".to_string(),
            name_de: "Balo-Plumber (Semantischer Universal-Router)".to_string(),
            description: "Analysiert beliebige Inhalte (Farbwerte wie #FF6B4A mit WCAG-Kontrast, Dateipfade, path:line, URLs oder freie Sätze) über die Zero-Leak-Firewall und leitet sie deterministisch oder per Vektor-Bedeutung an den passenden Ziel-Port weiter.".to_string(),
            tool_signatures: vec![
                "[ACTION:plumber preview <inhalt>] — Analysiert den Inhalt im Dry-Run und zeigt den Ziel-Port bzw. die Farbanalyse ohne Ausführung.".to_string(),
                "[ACTION:plumber route <inhalt>] — Routet und öffnet/führt den erkannten Ziel-Port sicher aus.".to_string(),
                "[ACTION:plumber ports] — Listet alle eingebauten und benutzerdefinierten Plumber-Ports auf.".to_string(),
                "[ACTION:plumber status] — Zeigt Status und Socket-Pfad von `balo-plumber`.".to_string(),
            ],
            safety_zone: SafetyZone::GreenInstant,
            semantic_keywords: vec![],
        },
        TalentDescriptor {
            id: "plan9_factotum".to_string(),
            name_de: "Balo-Factotum (Zero-Trust Schlüssel-Wächter)".to_string(),
            description: "Prüft Status, geladene Schlüssel-Metadaten (ohne Klartext!), Policy-Schutz und Audit-Log des deterministischen Geheimnis-Brokers `balo-factotum` sowie HMAC-Signaturen.".to_string(),
            tool_signatures: vec![
                "[ACTION:factotum status] — Zeigt Broker-Status, Policy-Modus und Anzahl geschützter Schlüssel.".to_string(),
                "[ACTION:factotum list] — Listet verfügbare Schlüssel-Metadaten (nur Fingerabdruck, niemals Klartext).".to_string(),
                "[ACTION:factotum audit [limit=10]] — Zeigt die letzten bereinigten Zugriffs-Audits.".to_string(),
                "[ACTION:factotum verify <key> | <message> | <sig_hex>] — Verifiziert eine HMAC-Signatur über den Broker.".to_string(),
            ],
            safety_zone: SafetyZone::GreenInstant,
            semantic_keywords: vec![],
        },
        TalentDescriptor {
            id: "plan9_venti".to_string(),
            name_de: "Balo-Venti (Inhaltsadressierte Semantische Zeitmaschine)".to_string(),
            description: "Erstellt deduplizierte SHA-256-Snapshots von Projekten/Ordnern, durchsucht Stände semantisch nach Bedeutung, vergleicht Snapshots (Diff), prüft Integrität gegen Bit-Rot und stellt Dateien sicher nicht-überschreibend wieder her.".to_string(),
            tool_signatures: vec![
                "[ACTION:venti status] — Zeigt Venti-Speicherstatistik (Blobs, Snapshots) und Btrfs-Snapshot-Wurzeln.".to_string(),
                "[ACTION:venti list [limit=15]] — Listet die neuesten Venti-Snapshots mit Score auf.".to_string(),
                "[ACTION:venti seal <pfad> | <label>] — Versiegelt eine Datei oder einen Ordner dedupliziert im Venti-Speicher.".to_string(),
                "[ACTION:venti search <beschreibung>] — Durchsucht versiegelte Snapshots semantisch nach Bedeutung.".to_string(),
                "[ACTION:venti diff <id1> | <id2>] — Vergleicht zwei Snapshot-Stände (hinzugefügt, geändert, entfernt).".to_string(),
                "[ACTION:venti restore <id> | <datei> | <zielordner>] — Stellt eine verifizierte Datei nicht-überschreibend wieder her.".to_string(),
                "[ACTION:venti verify] — Prüft alle gespeicherten Content-Blobs kryptografisch gegen Bit-Rot.".to_string(),
            ],
            safety_zone: SafetyZone::GreenInstant,
            semantic_keywords: vec![],
        },
    ]
}

/// CLI router for `balonixos-orchestrator <plumber|factotum|venti> ...`.
pub fn handle_cli(args: &[String]) {
    if args.is_empty() {
        eprintln!("Verwendung: balonixos-orchestrator <plumber|factotum|venti> <subcommand>");
        std::process::exit(1);
    }
    let home = HarnessIpcController::resolve_home_dir();
    match args[0].as_str() {
        "plumber" => plumber::daemon::handle_cli(&home, &args[1..]),
        "factotum" => factotum::daemon::handle_cli(&home, &args[1..]),
        "venti" => venti::daemon::handle_cli(&home, &args[1..]),
        other => {
            eprintln!("Unbekannter Plan-9-Dienst: {}", other);
            std::process::exit(1);
        }
    }
}
