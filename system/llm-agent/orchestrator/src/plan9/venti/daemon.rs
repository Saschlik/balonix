//! `balo-venti` Unix socket daemon, CLI, and Balo Talent handler.

use super::semantic::search_snapshots;
use super::VentiStore;
use crate::plan9::plumber::LiveRuntimeEmbedder;
use crate::plan9::{
    resolve_socket_path, send_jsonl_request, serve_private_jsonl_socket, MAX_JSONL_LINE_BYTES,
};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VentiIntent {
    Status,
    List {
        limit: usize,
    },
    Seal {
        path: String,
        label: String,
    },
    Search {
        query: String,
    },
    Diff {
        id_a: String,
        id_b: String,
    },
    Restore {
        snap_id: String,
        rel_path: String,
        target_dir: String,
    },
    Verify,
}

impl VentiIntent {
    /// Parses `[ACTION:venti <status|list|seal|search|diff|restore|verify ...>]`.
    pub fn parse_tool(cmd: &str) -> Option<Result<Self, String>> {
        let trimmed = cmd.trim();
        let lower = trimmed.to_lowercase();
        let rest = if lower == "venti" {
            return Some(Ok(Self::Status));
        } else if lower.starts_with("venti ") {
            trimmed.get(6..)?.trim()
        } else {
            return None;
        };

        let mut parts = rest.splitn(2, char::is_whitespace);
        let sub = parts.next()?.trim().to_lowercase();
        let tail = parts.next().unwrap_or("").trim();

        match sub.as_str() {
            "status" | "info" => Some(Ok(Self::Status)),
            "verify" | "check" => Some(Ok(Self::Verify)),
            "list" | "liste" | "snapshots" => {
                let limit = tail
                    .split_whitespace()
                    .find_map(|t| {
                        t.to_lowercase()
                            .strip_prefix("limit=")
                            .and_then(|v| v.parse().ok())
                    })
                    .or_else(|| tail.parse::<usize>().ok())
                    .unwrap_or(15)
                    .clamp(1, 50);
                Some(Ok(Self::List { limit }))
            }
            "seal" | "snapshot" | "sichern" => {
                if tail.is_empty() {
                    return Some(Err("Format: `venti seal <pfad> | <label>`".to_string()));
                }
                let (path, label) = tail
                    .split_once('|')
                    .map(|(p, l)| (p.trim(), l.trim()))
                    .unwrap_or((tail, ""));
                if path.is_empty() {
                    return Some(Err("Pfad darf nicht leer sein.".to_string()));
                }
                Some(Ok(Self::Seal {
                    path: path.to_string(),
                    label: label.to_string(),
                }))
            }
            "search" | "suche" | "find" => {
                if tail.is_empty() {
                    Some(Err("Bitte Suchbeschreibung angeben.".to_string()))
                } else {
                    Some(Ok(Self::Search {
                        query: tail.to_string(),
                    }))
                }
            }
            "diff" => {
                let Some((a, b)) = tail.split_once('|') else {
                    return Some(Err("Format: `venti diff <id1> | <id2>`".to_string()));
                };
                if a.trim().is_empty() || b.trim().is_empty() {
                    return Some(Err("Beide Snapshot-IDs angeben.".to_string()));
                }
                Some(Ok(Self::Diff {
                    id_a: a.trim().to_string(),
                    id_b: b.trim().to_string(),
                }))
            }
            "restore" | "recover" => {
                let segs: Vec<&str> = tail.split('|').map(str::trim).collect();
                if segs.len() != 3 || segs.iter().any(|s| s.is_empty()) {
                    return Some(Err(
                        "Format: `venti restore <id> | <datei> | <zielordner>`".to_string(),
                    ));
                }
                Some(Ok(Self::Restore {
                    snap_id: segs[0].to_string(),
                    rel_path: segs[1].to_string(),
                    target_dir: segs[2].to_string(),
                }))
            }
            _ => Some(Err(format!(
                "Unbekannte Venti-Aktion »{}« (erlaubt: status, list, seal, search, diff, restore, verify).",
                sub
            ))),
        }
    }
}

fn expand_user_path(home_dir: &str, raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/") {
        Path::new(home_dir).join(rest)
    } else if raw == "~" {
        PathBuf::from(home_dir)
    } else {
        PathBuf::from(raw)
    }
}

pub fn execute_venti_intent(home_dir: &str, intent: &VentiIntent) -> Result<String, String> {
    let store = VentiStore::default_for_home(home_dir);
    let embedder = LiveRuntimeEmbedder {
        home_dir: home_dir.to_string(),
    };

    match intent {
        VentiIntent::Status => {
            let st = store.status(home_dir);
            Ok(format!(
                "🕰️ **balo-venti Zeitmaschine:**\n- Speicher: `{}`\n- Content-Blobs (SHA-256): {}\n- Snapshots: {}\n- Btrfs-Wurzeln: {}",
                st.root_dir,
                st.blob_count,
                st.snapshot_count,
                if st.btrfs_roots.is_empty() {
                    "keine gefunden".to_string()
                } else {
                    st.btrfs_roots.join(", ")
                }
            ))
        }
        VentiIntent::List { limit } => {
            let list = store.list(*limit);
            if list.is_empty() {
                return Ok("🕰️ Noch keine Venti-Snapshots vorhanden.".to_string());
            }
            let mut out = vec![format!("🕰️ **Venti-Snapshots ({}):**", list.len())];
            for s in list {
                out.push(format!(
                    "- `{}` — **{}** ({} Dateien, {} Bytes, Score `{}…`)",
                    s.id,
                    s.label,
                    s.file_count,
                    s.total_bytes,
                    &s.tree_score[..12]
                ));
            }
            Ok(out.join("\n"))
        }
        VentiIntent::Seal { path, label } => {
            let p = expand_user_path(home_dir, path);
            let rep = store.seal(&p, label, Some(&embedder))?;
            Ok(format!(
                "✓ 🕰️ Versiegelt als `{}` (**{}**): {} Datei(en), {} neu / {} dedupliziert, Score `{}…`.",
                rep.id,
                rep.label,
                rep.file_count,
                rep.new_blobs,
                rep.reused_blobs,
                &rep.tree_score[..12]
            ))
        }
        VentiIntent::Search { query } => {
            let hits = search_snapshots(&store, query, 10, Some(&embedder));
            if hits.is_empty() {
                return Ok(format!(
                    "Keine Venti-Snapshots passend zu »{}« gefunden.",
                    query
                ));
            }
            let mut out = vec![format!("🕰️ **Treffer für »{}«:**", query)];
            for h in hits {
                out.push(format!(
                    "- `{}` — **{}** (Score {:.2}, {})",
                    h.id, h.label, h.score, h.mode
                ));
            }
            Ok(out.join("\n"))
        }
        VentiIntent::Diff { id_a, id_b } => {
            let d = store.diff(id_a, id_b)?;
            Ok(format!(
                "🕰️ **Venti-Diff `{}` → `{}`:**\n- Hinzugefügt: {}\n- Geändert: {}\n- Entfernt: {}\n- Unverändert: {}",
                d.id_a,
                d.id_b,
                d.added.len(),
                d.modified.len(),
                d.removed.len(),
                d.unchanged
            ))
        }
        VentiIntent::Restore {
            snap_id,
            rel_path,
            target_dir,
        } => {
            let dst = expand_user_path(home_dir, target_dir);
            let out = store.restore(snap_id, rel_path, &dst)?;
            Ok(format!(
                "✓ 🕰️ Verifizierte Datei wiederhergestellt nach **{}**.",
                out.display()
            ))
        }
        VentiIntent::Verify => {
            let rep = store.verify()?;
            if rep.corrupted.is_empty() {
                Ok(format!(
                    "✓ 🛡️ Venti-Integritätsprüfung OK: {}/{} Content-Blobs bit-exakt.",
                    rep.ok_blobs, rep.checked_blobs
                ))
            } else {
                Err(format!(
                    "🚨 Bit-Rot erkannt in {} Blob(s): {}",
                    rep.corrupted.len(),
                    rep.corrupted.join(", ")
                ))
            }
        }
    }
}

pub fn run_daemon(home_dir: &str) {
    let sock_path = resolve_socket_path(home_dir, "balo-venti");
    let home = home_dir.to_string();

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Tokio-Start für balo-venti fehlgeschlagen: {}", e);
            std::process::exit(1);
        }
    };

    rt.block_on(async move {
        if let Err(e) =
            serve_private_jsonl_socket(&sock_path, MAX_JSONL_LINE_BYTES, move |_peer, req| {
                let h = home.clone();
                async move { handle_socket_request(&h, req) }
            })
            .await
        {
            eprintln!("balo-venti beendet mit Fehler: {}", e);
            std::process::exit(1);
        }
    });
}

fn handle_socket_request(home_dir: &str, req: serde_json::Value) -> serde_json::Value {
    let store = VentiStore::default_for_home(home_dir);
    let embedder = LiveRuntimeEmbedder {
        home_dir: home_dir.to_string(),
    };
    let op = req.get("op").and_then(|v| v.as_str()).unwrap_or("status");

    match op {
        "status" => serde_json::json!({ "ok": true, "status": store.status(home_dir) }),
        "list" => {
            let limit = req.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
            serde_json::json!({ "ok": true, "snapshots": store.list(limit) })
        }
        "seal" => {
            let path = req.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let label = req.get("label").and_then(|v| v.as_str()).unwrap_or("");
            let p = expand_user_path(home_dir, path);
            match store.seal(&p, label, Some(&embedder)) {
                Ok(rep) => serde_json::json!({ "ok": true, "report": rep }),
                Err(e) => serde_json::json!({ "ok": false, "error": e }),
            }
        }
        "search" => {
            let query = req.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let limit = req.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
            let hits = search_snapshots(&store, query, limit, Some(&embedder));
            serde_json::json!({ "ok": true, "hits": hits })
        }
        "diff" => {
            let id_a = req.get("id_a").and_then(|v| v.as_str()).unwrap_or("");
            let id_b = req.get("id_b").and_then(|v| v.as_str()).unwrap_or("");
            match store.diff(id_a, id_b) {
                Ok(diff) => serde_json::json!({ "ok": true, "diff": diff }),
                Err(e) => serde_json::json!({ "ok": false, "error": e }),
            }
        }
        "restore" => {
            let id = req.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let rel = req.get("rel_path").and_then(|v| v.as_str()).unwrap_or("");
            let dst = req.get("target_dir").and_then(|v| v.as_str()).unwrap_or("");
            match store.restore(id, rel, &expand_user_path(home_dir, dst)) {
                Ok(out) => serde_json::json!({ "ok": true, "restored_path": out }),
                Err(e) => serde_json::json!({ "ok": false, "error": e }),
            }
        }
        "verify" => match store.verify() {
            Ok(rep) => serde_json::json!({ "ok": rep.corrupted.is_empty(), "report": rep }),
            Err(e) => serde_json::json!({ "ok": false, "error": e }),
        },
        other => serde_json::json!({
            "ok": false,
            "error": format!("Unbekannte Venti-Operation: {}", other)
        }),
    }
}

pub fn handle_cli(home_dir: &str, args: &[String]) {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("status");
    let sock = resolve_socket_path(home_dir, "balo-venti");

    let req = match sub {
        "daemon" => {
            run_daemon(home_dir);
            return;
        }
        "seal" if args.len() >= 2 => {
            let path = args[1].clone();
            let mut label = String::new();
            let mut i = 2usize;
            while i < args.len() {
                if args[i] == "--label" && i + 1 < args.len() {
                    i += 1;
                    label = args[i].clone();
                }
                i += 1;
            }
            serde_json::json!({ "op": "seal", "path": path, "label": label })
        }
        "list" => {
            let limit = args
                .get(1)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(20);
            serde_json::json!({ "op": "list", "limit": limit })
        }
        "search" if args.len() >= 2 => {
            serde_json::json!({ "op": "search", "query": args[1..].join(" ") })
        }
        "diff" if args.len() >= 3 => {
            serde_json::json!({ "op": "diff", "id_a": args[1], "id_b": args[2] })
        }
        "restore" if args.len() >= 4 => {
            serde_json::json!({
                "op": "restore",
                "id": args[1],
                "rel_path": args[2],
                "target_dir": args[3],
            })
        }
        "verify" => serde_json::json!({ "op": "verify" }),
        _ => serde_json::json!({ "op": "status" }),
    };

    let resp =
        send_jsonl_request(&sock, &req).unwrap_or_else(|_| handle_socket_request(home_dir, req));
    println!("{}", serde_json::to_string_pretty(&resp).unwrap());
}
