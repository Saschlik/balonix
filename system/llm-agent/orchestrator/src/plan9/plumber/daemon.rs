//! `balo-plumber` Unix socket daemon, CLI, and Balo Talent handler.

use super::{
    execute_verdict, load_all_ports, route_message, LiveRuntimeEmbedder, PlumbMessage, PlumbVerdict,
};
use crate::harness::layer6_talents::schedule::now_epoch_secs;
use crate::harness::resolve_system_bin;
use crate::plan9::{
    resolve_socket_path, send_jsonl_request, serve_private_jsonl_socket, MAX_JSONL_LINE_BYTES,
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::process::Command;
use std::sync::{Arc, Mutex};

const HISTORY_CAPACITY: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedactedPlumbEvent {
    pub epoch: u64,
    pub src: String,
    pub port_id: Option<String>,
    pub status: String,
    pub preview_de: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlumberIntent {
    Preview { data: String },
    Route { data: String },
    Ports,
    Status,
}

impl PlumberIntent {
    /// Parses `[ACTION:plumber <preview|route|ports|status> ...]`.
    pub fn parse_tool(cmd: &str) -> Option<Result<Self, String>> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();
        let rest = if lower == "plumber" {
            return Some(Ok(Self::Status));
        } else if lower.starts_with("plumber ") {
            trimmed.get(8..)?.trim()
        } else {
            return None;
        };

        let mut parts = rest.splitn(2, char::is_whitespace);
        let sub = parts.next()?.trim().to_lowercase();
        let tail = parts.next().unwrap_or("").trim();

        match sub.as_str() {
            "status" | "info" => Some(Ok(Self::Status)),
            "ports" | "liste" => Some(Ok(Self::Ports)),
            "preview" | "vorschau" | "dry-run" => {
                if tail.is_empty() {
                    Some(Err("Bitte Inhalt für Plumber-Vorschau angeben.".to_string()))
                } else {
                    Some(Ok(Self::Preview {
                        data: tail.to_string(),
                    }))
                }
            }
            "route" | "send" | "plumb" => {
                if tail.is_empty() {
                    Some(Err("Bitte Inhalt zum Weiterleiten angeben.".to_string()))
                } else {
                    Some(Ok(Self::Route {
                        data: tail.to_string(),
                    }))
                }
            }
            _ => Some(Ok(Self::Preview {
                data: rest.to_string(),
            })),
        }
    }
}

pub fn execute_plumber_intent(home_dir: &str, intent: &PlumberIntent) -> Result<String, String> {
    match intent {
        PlumberIntent::Status => {
            let sock = resolve_socket_path(home_dir, "balo-plumber");
            let ports = load_all_ports(home_dir);
            Ok(format!(
                "🔧 **balo-plumber Status:**\n- Socket: `{}` ({})\n- Registrierte Ports: {}",
                sock.display(),
                if sock.exists() {
                    "aktiv"
                } else {
                    "Standby / CLI"
                },
                ports.len()
            ))
        }
        PlumberIntent::Ports => {
            let ports = load_all_ports(home_dir);
            let mut lines = vec![format!("🔧 **balo-plumber Ports ({}):**", ports.len())];
            for p in ports {
                lines.push(format!("- `{}` — {} ({})", p.id, p.label_de, p.kind_hint));
            }
            Ok(lines.join("\n"))
        }
        PlumberIntent::Preview { data } => {
            let msg = PlumbMessage {
                src: "balo".into(),
                dst: None,
                wdir: Some(home_dir.to_string()),
                kind: None,
                data: data.clone(),
                dry_run: true,
            };
            let embedder = LiveRuntimeEmbedder {
                home_dir: home_dir.to_string(),
            };
            let verdict = route_message(home_dir, &msg, Some(&embedder));
            execute_verdict(home_dir, &verdict, true)
        }
        PlumberIntent::Route { data } => {
            let msg = PlumbMessage {
                src: "balo".into(),
                dst: None,
                wdir: Some(home_dir.to_string()),
                kind: None,
                data: data.clone(),
                dry_run: false,
            };
            let embedder = LiveRuntimeEmbedder {
                home_dir: home_dir.to_string(),
            };
            let verdict = route_message(home_dir, &msg, Some(&embedder));
            execute_verdict(home_dir, &verdict, false)
        }
    }
}

fn summarize_verdict(src: &str, verdict: &PlumbVerdict) -> RedactedPlumbEvent {
    let (port_id, status, preview_de) = match verdict {
        PlumbVerdict::Routed {
            port_id,
            preview_de,
            ..
        } => (Some(port_id.clone()), "routed", preview_de.clone()),
        PlumbVerdict::BlockedSecret { reason } => (None, "blocked_secret", reason.clone()),
        PlumbVerdict::BlockedForbiddenPath { reason } => {
            (None, "blocked_forbidden", reason.clone())
        }
        PlumbVerdict::Ambiguous { reason, .. } => (None, "ambiguous", reason.clone()),
        PlumbVerdict::NoMatch { reason } => (None, "no_match", reason.clone()),
        PlumbVerdict::Error { reason } => (None, "error", reason.clone()),
    };
    RedactedPlumbEvent {
        epoch: now_epoch_secs(),
        src: src.to_string(),
        port_id,
        status: status.to_string(),
        preview_de,
    }
}

pub fn run_daemon(home_dir: &str) {
    let sock_path = resolve_socket_path(home_dir, "balo-plumber");
    let history = Arc::new(Mutex::new(VecDeque::<RedactedPlumbEvent>::with_capacity(
        HISTORY_CAPACITY,
    )));
    let home = home_dir.to_string();

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Tokio-Start für balo-plumber fehlgeschlagen: {}", e);
            std::process::exit(1);
        }
    };

    rt.block_on(async move {
        if let Err(e) =
            serve_private_jsonl_socket(&sock_path, MAX_JSONL_LINE_BYTES, move |_peer, req| {
                let home_inner = home.clone();
                let history_inner = Arc::clone(&history);
                async move { handle_socket_request(&home_inner, &history_inner, req) }
            })
            .await
        {
            eprintln!("balo-plumber beendet mit Fehler: {}", e);
            std::process::exit(1);
        }
    });
}

fn handle_socket_request(
    home_dir: &str,
    history: &Mutex<VecDeque<RedactedPlumbEvent>>,
    req: serde_json::Value,
) -> serde_json::Value {
    let op = req.get("op").and_then(|v| v.as_str()).unwrap_or("plumb");
    match op {
        "status" => serde_json::json!({
            "ok": true,
            "daemon": "balo-plumber",
            "socket": resolve_socket_path(home_dir, "balo-plumber"),
            "ports": load_all_ports(home_dir).len(),
        }),
        "ports" => serde_json::json!({
            "ok": true,
            "ports": load_all_ports(home_dir),
        }),
        "history" => {
            let items: Vec<RedactedPlumbEvent> = history
                .lock()
                .map(|q| q.iter().cloned().collect())
                .unwrap_or_default();
            serde_json::json!({ "ok": true, "history": items })
        }
        "plumb" => {
            let msg: PlumbMessage = match req
                .get("message")
                .cloned()
                .map(serde_json::from_value)
                .unwrap_or_else(|| serde_json::from_value(req.clone()))
            {
                Ok(m) => m,
                Err(e) => {
                    return serde_json::json!({
                        "ok": false,
                        "error": format!("Ungültige Plumb-Nachricht: {}", e)
                    })
                }
            };
            let embedder = LiveRuntimeEmbedder {
                home_dir: home_dir.to_string(),
            };
            let verdict = route_message(home_dir, &msg, Some(&embedder));
            let exec_result = execute_verdict(home_dir, &verdict, msg.dry_run);

            if let Ok(mut q) = history.lock() {
                if q.len() >= HISTORY_CAPACITY {
                    q.pop_front();
                }
                q.push_back(summarize_verdict(&msg.src, &verdict));
            }

            serde_json::json!({
                "ok": exec_result.is_ok(),
                "verdict": verdict,
                "execution": exec_result.unwrap_or_else(|e| e),
            })
        }
        other => serde_json::json!({
            "ok": false,
            "error": format!("Unbekannte Plumber-Operation: {}", other)
        }),
    }
}

pub fn handle_cli(home_dir: &str, args: &[String]) {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("status");
    let sock = resolve_socket_path(home_dir, "balo-plumber");

    match sub {
        "daemon" => run_daemon(home_dir),
        "ports" => {
            if let Ok(resp) = send_jsonl_request(&sock, &serde_json::json!({ "op": "ports" })) {
                println!("{}", serde_json::to_string_pretty(&resp).unwrap());
            } else {
                let ports = load_all_ports(home_dir);
                println!("{}", serde_json::to_string_pretty(&ports).unwrap());
            }
        }
        "history" => match send_jsonl_request(&sock, &serde_json::json!({ "op": "history" })) {
            Ok(resp) => println!("{}", serde_json::to_string_pretty(&resp).unwrap()),
            Err(e) => {
                eprintln!("{}", e);
                std::process::exit(1);
            }
        },
        "clipboard" => {
            let dry_run = args.iter().any(|a| a == "--dry-run");
            let wl_paste = resolve_system_bin("wl-paste");
            let clip = Command::new(wl_paste)
                .arg("--no-newline")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                .unwrap_or_default();
            cli_send_plumb(home_dir, &sock, "clipboard", None, None, &clip, dry_run);
        }
        "send" => {
            let mut dry_run = false;
            let mut src = "cli".to_string();
            let mut dst: Option<String> = None;
            let mut wdir: Option<String> = None;
            let mut payload: Vec<String> = Vec::new();
            let mut i = 1usize;
            while i < args.len() {
                match args[i].as_str() {
                    "--dry-run" => dry_run = true,
                    "--src" if i + 1 < args.len() => {
                        i += 1;
                        src = args[i].clone();
                    }
                    "--dst" if i + 1 < args.len() => {
                        i += 1;
                        dst = Some(args[i].clone());
                    }
                    "--wdir" if i + 1 < args.len() => {
                        i += 1;
                        wdir = Some(args[i].clone());
                    }
                    other => payload.push(other.to_string()),
                }
                i += 1;
            }
            cli_send_plumb(
                home_dir,
                &sock,
                &src,
                dst,
                wdir,
                &payload.join(" "),
                dry_run,
            );
        }
        _ => {
            let resp = send_jsonl_request(&sock, &serde_json::json!({ "op": "status" }))
                .unwrap_or_else(|_| {
                    serde_json::json!({
                        "ok": true,
                        "daemon": "balo-plumber",
                        "socket": sock,
                        "running": false,
                        "ports": load_all_ports(home_dir).len(),
                    })
                });
            println!("{}", serde_json::to_string_pretty(&resp).unwrap());
        }
    }
}

fn cli_send_plumb(
    home_dir: &str,
    sock: &std::path::Path,
    src: &str,
    dst: Option<String>,
    wdir: Option<String>,
    data: &str,
    dry_run: bool,
) {
    let msg = PlumbMessage {
        src: src.to_string(),
        dst,
        wdir,
        kind: None,
        data: data.to_string(),
        dry_run,
    };
    if let Ok(resp) =
        send_jsonl_request(sock, &serde_json::json!({ "op": "plumb", "message": msg }))
    {
        println!("{}", serde_json::to_string_pretty(&resp).unwrap());
        return;
    }
    let embedder = LiveRuntimeEmbedder {
        home_dir: home_dir.to_string(),
    };
    let verdict = route_message(home_dir, &msg, Some(&embedder));
    let exec = execute_verdict(home_dir, &verdict, dry_run);
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "ok": exec.is_ok(),
            "verdict": verdict,
            "execution": exec.unwrap_or_else(|e| e),
        }))
        .unwrap()
    );
}
