//! `balo-factotum` Unix socket daemon, CLI, and Balo Talent handler.

use super::{FactotumPolicy, FactotumRequest, FactotumVault};
use crate::plan9::{
    resolve_socket_path, send_jsonl_request, serve_private_jsonl_socket, MAX_JSONL_LINE_BYTES,
};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FactotumIntent {
    Status,
    List,
    Audit {
        limit: usize,
    },
    Verify {
        key: String,
        message: String,
        signature_hex: String,
    },
}

impl FactotumIntent {
    /// Parses `[ACTION:factotum <status|list|audit|verify ...>]`.
    pub fn parse_tool(cmd: &str) -> Option<Result<Self, String>> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();
        let rest = if lower == "factotum" {
            return Some(Ok(Self::Status));
        } else if lower.starts_with("factotum ") {
            trimmed.get(9..)?.trim()
        } else {
            return None;
        };

        let mut parts = rest.splitn(2, char::is_whitespace);
        let sub = parts.next()?.trim().to_lowercase();
        let tail = parts.next().unwrap_or("").trim();

        match sub.as_str() {
            "status" | "info" => Some(Ok(Self::Status)),
            "list" | "keys" | "liste" => Some(Ok(Self::List)),
            "audit" | "log" => {
                let limit = tail
                    .split_whitespace()
                    .find_map(|t| {
                        t.to_lowercase()
                            .strip_prefix("limit=")
                            .and_then(|v| v.parse().ok())
                    })
                    .or_else(|| tail.parse::<usize>().ok())
                    .unwrap_or(10)
                    .clamp(1, 50);
                Some(Ok(Self::Audit { limit }))
            }
            "verify" | "check" => {
                let segs: Vec<&str> = tail.split('|').map(str::trim).collect();
                if segs.len() != 3 || segs.iter().any(|s| s.is_empty()) {
                    return Some(Err(
                        "Format: `factotum verify <key> | <message> | <sig_hex>`".to_string(),
                    ));
                }
                Some(Ok(Self::Verify {
                    key: segs[0].to_string(),
                    message: segs[1].to_string(),
                    signature_hex: segs[2].to_string(),
                }))
            }
            _ => Some(Err(format!(
                "Unbekannte Factotum-Aktion »{}« (erlaubt: status, list, audit, verify).",
                sub
            ))),
        }
    }
}

pub fn execute_factotum_intent(home_dir: &str, intent: &FactotumIntent) -> Result<String, String> {
    let sock = resolve_socket_path(home_dir, "balo-factotum");
    let req = match intent {
        FactotumIntent::Status => serde_json::to_value(FactotumRequest::Status),
        FactotumIntent::List => serde_json::to_value(FactotumRequest::ListKeys),
        FactotumIntent::Audit { limit } => {
            serde_json::to_value(FactotumRequest::AuditLog { limit: *limit })
        }
        FactotumIntent::Verify {
            key,
            message,
            signature_hex,
        } => serde_json::to_value(FactotumRequest::VerifyHmac {
            key: key.clone(),
            message: message.clone(),
            signature_hex: signature_hex.clone(),
        }),
    }
    .map_err(|e| e.to_string())?;

    if !sock.exists() {
        return match intent {
            FactotumIntent::Status => {
                let policy_path = default_policy_path(home_dir);
                let policy = FactotumPolicy::load_or_default(&policy_path).unwrap_or_default();
                Ok(format!(
                    "🔐 **balo-factotum Status (Daemon im Standby):**\n- Socket: `{}`\n- Default-Deny: {}\n- Policy-Regeln: {}\n- KI im Krypto-Pfad: Nein (0 %)",
                    sock.display(),
                    policy.default_deny,
                    policy.rules.len()
                ))
            }
            _ => Err(format!(
                "balo-factotum-Daemon läuft nicht (Socket `{}` nicht aktiv).",
                sock.display()
            )),
        };
    }

    let resp = send_jsonl_request(&sock, &req)?;
    Ok(serde_json::to_string_pretty(&resp).unwrap_or_default())
}

pub fn default_policy_path(home_dir: &str) -> PathBuf {
    Path::new(home_dir).join(".config/balonix/factotum-policy.json")
}

pub fn run_daemon(home_dir: &str, agenix_dir: &Path, policy_path: &Path) {
    let sock_path = resolve_socket_path(home_dir, "balo-factotum");
    let policy = FactotumPolicy::load_or_default(policy_path).unwrap_or_else(|e| {
        eprintln!(
            "Warnung bei Policy {}: {} — nutze Default-Deny.",
            policy_path.display(),
            e
        );
        FactotumPolicy::default()
    });
    let mut vault = FactotumVault::new(policy);
    if agenix_dir.is_dir() {
        let _ = vault.load_agenix_dir(agenix_dir);
    }

    let shared_vault = Arc::new(Mutex::new(vault));
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Tokio-Start für balo-factotum fehlgeschlagen: {}", e);
            std::process::exit(1);
        }
    };

    rt.block_on(async move {
        if let Err(e) =
            serve_private_jsonl_socket(&sock_path, MAX_JSONL_LINE_BYTES, move |peer, req| {
                let vault_ref = Arc::clone(&shared_vault);
                async move {
                    let parsed: FactotumRequest = match serde_json::from_value(req) {
                        Ok(r) => r,
                        Err(e) => {
                            return serde_json::json!({
                                "ok": false,
                                "error": format!("Ungültige Factotum-Anfrage: {}", e)
                            })
                        }
                    };
                    match vault_ref.lock() {
                        Ok(mut v) => {
                            let resp = v.authorize_and_execute(&peer, parsed);
                            serde_json::to_value(resp).unwrap_or_else(
                                |e| serde_json::json!({ "ok": false, "error": e.to_string() }),
                            )
                        }
                        Err(_) => serde_json::json!({
                            "ok": false,
                            "error": "Interner Vault-Lock-Fehler."
                        }),
                    }
                }
            })
            .await
        {
            eprintln!("balo-factotum beendet mit Fehler: {}", e);
            std::process::exit(1);
        }
    });
}

pub fn handle_cli(home_dir: &str, args: &[String]) {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("status");
    let sock = resolve_socket_path(home_dir, "balo-factotum");

    match sub {
        "daemon" => {
            let mut agenix_dir = std::env::var("BALO_FACTOTUM_AGENIX_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|_| PathBuf::from("/run/agenix"));
            let mut policy_path = default_policy_path(home_dir);
            let mut i = 1usize;
            while i < args.len() {
                match args[i].as_str() {
                    "--agenix-dir" if i + 1 < args.len() => {
                        i += 1;
                        agenix_dir = PathBuf::from(&args[i]);
                    }
                    "--policy" if i + 1 < args.len() => {
                        i += 1;
                        policy_path = PathBuf::from(&args[i]);
                    }
                    _ => {}
                }
                i += 1;
            }
            run_daemon(home_dir, &agenix_dir, &policy_path);
        }
        "init-policy" => {
            let p = default_policy_path(home_dir);
            if p.exists() {
                println!("Policy existiert bereits unter {}", p.display());
                return;
            }
            if let Some(parent) = p.parent() {
                let _ = fs::create_dir_all(parent);
                let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
            }
            let content = format!("{}\n", FactotumPolicy::starter_template_json());
            if let Err(e) = fs::write(&p, content) {
                eprintln!("Fehler beim Schreiben: {}", e);
                std::process::exit(1);
            }
            let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o600));
            println!("✓ Starter-Policy (0600) erstellt: {}", p.display());
        }
        "list" => send_and_print(&sock, FactotumRequest::ListKeys),
        "audit" => {
            let limit = args
                .get(1)
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(20);
            send_and_print(&sock, FactotumRequest::AuditLog { limit });
        }
        "sign" if args.len() >= 3 => {
            send_and_print(
                &sock,
                FactotumRequest::SignHmac {
                    key: args[1].clone(),
                    message: args[2..].join(" "),
                },
            );
        }
        "verify" if args.len() >= 4 => {
            send_and_print(
                &sock,
                FactotumRequest::VerifyHmac {
                    key: args[1].clone(),
                    message: args[2].clone(),
                    signature_hex: args[3].clone(),
                },
            );
        }
        "derive" if args.len() >= 3 => {
            let ttl_secs = args
                .get(3)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(300);
            send_and_print(
                &sock,
                FactotumRequest::DeriveScopedToken {
                    key: args[1].clone(),
                    scope: args[2].clone(),
                    ttl_secs,
                },
            );
        }
        _ => {
            if let Ok(req) = serde_json::to_value(FactotumRequest::Status) {
                if let Ok(resp) = send_jsonl_request(&sock, &req) {
                    println!("{}", serde_json::to_string_pretty(&resp).unwrap());
                    return;
                }
            }
            let policy_path = default_policy_path(home_dir);
            let policy = FactotumPolicy::load_or_default(&policy_path).unwrap_or_default();
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "ok": true,
                    "daemon": "balo-factotum",
                    "socket": sock,
                    "running": false,
                    "default_deny": policy.default_deny,
                    "policy_rules": policy.rules.len(),
                    "ai_in_crypto_path": false,
                    "plaintext_export_supported": false,
                }))
                .unwrap()
            );
        }
    }
}

fn send_and_print(sock: &Path, req: FactotumRequest) {
    let val = serde_json::to_value(req).unwrap();
    match send_jsonl_request(sock, &val) {
        Ok(resp) => println!("{}", serde_json::to_string_pretty(&resp).unwrap()),
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(1);
        }
    }
}
