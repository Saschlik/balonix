//! Layer 8: Experience & Interaction Layer (UI, Quickshell Socket & IPC)
//!
//! - Real-time Unix Domain Socket (`/run/user/$UID/balonix-harness.sock`) & persistent stdio stream.
//! - Sub-millisecond CLI entrypoints for Quickshell Unified Omni-Bar and Balonix Settings.
//! - Formats payloads specifically for the Borderless TL;DR Disclaimer-Card (`border.width: 0`).

use crate::harness::feedback_memory::{
    FeedbackKind, FeedbackMemoryStore, CANCEL_PREFIX, CONFIRM_PREFIX,
};
use crate::harness::layer1_weights::{default_model_lineup, VramHeadroomGuard, WeightsSource};
use crate::harness::layer2_runtime::{ComputeEndpoint, ComputeRuntimeManager};
use crate::harness::layer3_perception::PerceptionEngine;
use crate::harness::layer4_scheduler::CognitiveScheduler;
use crate::harness::layer5_safety::ZeroCostUndoManager;
use crate::harness::layer6_talents::{BundledTransactionDiff, TalentRegistry};
use crate::harness::layer7_memory::MemoryStore;
use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

pub struct HarnessIpcController;

impl HarnessIpcController {
    pub fn resolve_home_dir() -> String {
        env::var("HOME").unwrap_or_else(|_| {
            let user = env::var("USER").unwrap_or_else(|_| "user".to_string());
            format!("/home/{}", user)
        })
    }

    pub fn resolve_socket_path() -> String {
        let runtime_dir = crate::harness::get_user_runtime_dir();
        if Path::new(&runtime_dir).exists() {
            return format!("{}/balonix-harness.sock", runtime_dir);
        }
        let home = Self::resolve_home_dir();
        let fallback_dir = format!("{}/.local/state/balonix", home);
        let _ = fs::create_dir_all(&fallback_dir);
        let _ = fs::set_permissions(&fallback_dir, fs::Permissions::from_mode(0o700));
        format!("{}/balonix-harness.sock", fallback_dir)
    }

    /// Handle CLI invocations: `balonixos-orchestrator harness <subcommand> [args...]`
    pub fn handle_cli(args: &[String]) {
        let home = Self::resolve_home_dir();
        if args.is_empty() {
            Self::print_full_status(&home);
            return;
        }

        let sub = args[0].as_str();
        let rest = &args[1..];

        match sub {
            "route" | "analyze" => {
                let query = rest.join(" ");
                let resp = CognitiveScheduler::route_and_execute(&home, &query, false);
                Self::print_quickshell_compatible_response(&resp);
            }
            "search" | "live-search" => {
                let query = rest.join(" ");
                let resp = CognitiveScheduler::route_and_execute(&home, &query, true);
                Self::print_quickshell_compatible_response(&resp);
            }
            "apply" => {
                let raw_json = rest.join(" ");
                Self::handle_apply(&home, &raw_json);
            }
            "undo" => {
                let undo_mgr = ZeroCostUndoManager::new(&home);
                match undo_mgr.undo_last() {
                    Ok(tx) => {
                        let recorded_fb =
                            FeedbackMemoryStore::new(&home).record_undo_from_transaction(&tx);
                        let undone_epoch = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(tx.timestamp_epoch);
                        let tx_card =
                            crate::harness::layer4_scheduler::TransactionCardInfo::from_undone(
                                &tx,
                                undone_epoch,
                            );
                        let remaining_undo = !undo_mgr.load_history().is_empty();
                        let out = serde_json::json!({
                            "success": true,
                            "message": format!("Rückgängig (Strg+Z): {}", tx.summary),
                            "tx_id": tx.tx_id,
                            "can_undo": remaining_undo,
                            "feedback_recorded": recorded_fb.is_some(),
                            "transaction": tx_card
                        });
                        println!("{}", serde_json::to_string(&out).unwrap());
                    }
                    Err(e) => {
                        let out = serde_json::json!({
                            "success": false,
                            "error": e
                        });
                        println!("{}", serde_json::to_string(&out).unwrap());
                    }
                }
            }
            "record-discard" => {
                if !rest.is_empty() {
                    let phrase = &rest[0];
                    let summary = if rest.len() >= 2 {
                        rest[1..].join(" ")
                    } else {
                        phrase.clone()
                    };
                    let recorded = FeedbackMemoryStore::new(&home).record_contradiction(
                        FeedbackKind::Discarded,
                        phrase,
                        &summary,
                        None,
                        None,
                    );
                    println!(
                        "{}",
                        serde_json::json!({
                            "success": recorded.is_some(),
                            "entry_id": recorded.as_ref().map(|e| e.id.as_str())
                        })
                    );
                }
            }
            "feedback-list" => {
                let items = FeedbackMemoryStore::new(&home).load_summaries();
                println!("{}", serde_json::to_string_pretty(&items).unwrap());
            }
            "feedback-delete" => {
                if let Some(entry_id) = rest.first() {
                    let ok = FeedbackMemoryStore::new(&home).delete_entry(entry_id);
                    println!(
                        "{}",
                        serde_json::json!({ "success": ok, "deleted_id": entry_id })
                    );
                }
            }
            "record-ab" => {
                if rest.len() >= 3 {
                    let phrase = &rest[0];
                    let talent_id = &rest[1];
                    let label = &rest[2];
                    let exec_query = if rest.len() >= 4 {
                        rest[3..].join(" ")
                    } else {
                        phrase.clone()
                    };
                    if let Some(entry_id) = talent_id.strip_prefix(CONFIRM_PREFIX) {
                        let _ =
                            FeedbackMemoryStore::new(&home).confirm_override(entry_id, &exec_query);
                        let resp = CognitiveScheduler::route_and_execute(&home, &exec_query, false);
                        Self::print_quickshell_compatible_response(&resp);
                    } else if let Some(entry_id) = talent_id.strip_prefix(CANCEL_PREFIX) {
                        let _ = FeedbackMemoryStore::new(&home).reinforce_cancel(entry_id);
                        let undo_mgr = ZeroCostUndoManager::new(&home);
                        let has_undo = !undo_mgr.load_history().is_empty();
                        let cfg = MemoryStore::new(&home).load_config();
                        let resp = CognitiveScheduler::finalize_response(
                            std::time::Instant::now(),
                            1,
                            "Stufe 1: Rückmelde-Gedächtnis (Abgebrochen)",
                            cfg.show_routing_telemetry,
                            "agent_response",
                            "Alles klar — ich habe nichts ausgeführt. Sag mir einfach kurz anders, was du stattdessen möchtest.".to_string(),
                            Vec::new(),
                            Vec::new(),
                            None,
                            None,
                            has_undo,
                            None,
                        );
                        Self::print_quickshell_compatible_response(&resp);
                    } else {
                        let store = MemoryStore::new(&home);
                        let _ = store.record_ab_choice(phrase, talent_id, label);
                        let resp = CognitiveScheduler::route_and_execute(&home, &exec_query, false);
                        Self::print_quickshell_compatible_response(&resp);
                    }
                }
            }
            "privacy-list" => {
                let store = MemoryStore::new(&home);
                let apps = store.load_privacy_apps();
                println!("{}", serde_json::to_string_pretty(&apps).unwrap());
            }
            "privacy-toggle" => {
                if rest.len() >= 2 {
                    let app_id = &rest[0];
                    let blocked = rest[1] == "true" || rest[1] == "1";
                    let label = rest.get(2).map(|s| s.as_str());
                    let store = MemoryStore::new(&home);
                    let apps = store.toggle_privacy_app(app_id, blocked, label);
                    let out = serde_json::json!({
                        "success": true,
                        "apps": apps
                    });
                    println!("{}", serde_json::to_string(&out).unwrap());
                }
            }
            "privacy-remove" => {
                if let Some(app_id) = rest.first() {
                    let store = MemoryStore::new(&home);
                    let apps = store.remove_privacy_app(app_id);
                    let out = serde_json::json!({
                        "success": true,
                        "apps": apps
                    });
                    println!("{}", serde_json::to_string(&out).unwrap());
                }
            }
            "memory-clear" => {
                let store = MemoryStore::new(&home);
                store.clear_all_memory();
                let out = serde_json::json!({
                    "success": true,
                    "message": "A/B-Präferenzen und Kurzzeitgedächtnis geleert."
                });
                println!("{}", serde_json::to_string(&out).unwrap());
            }
            "ab-delete" => {
                if let Some(pref_id) = rest.first() {
                    let store = MemoryStore::new(&home);
                    let ok = store.delete_ab_preference(pref_id);
                    println!(
                        "{}",
                        serde_json::json!({ "success": ok, "deleted_id": pref_id })
                    );
                }
            }
            "config-set" => {
                if rest.len() >= 2 {
                    Self::handle_config_set(&home, &rest[0], &rest[1..].join(" "));
                }
            }
            "daemon" | "--daemon" => {
                Self::run_stdio_daemon(&home);
            }
            "socket-daemon" => {
                Self::run_unix_socket_daemon(&home);
            }
            _ => {
                Self::print_full_status(&home);
            }
        }
    }

    pub fn format_quickshell_compatible_json(
        resp: &crate::harness::layer4_scheduler::HarnessRouteResponse,
    ) -> String {
        if let Some(bundle) = &resp.bundled_transaction {
            let out = serde_json::json!({
                "type": "intent",
                "active_stage": resp.active_stage,
                "stage_name": resp.stage_name,
                "show_stage_telemetry": resp.show_stage_telemetry,
                "latency_ms": resp.latency_ms,
                "summary": bundle.tldr_summary,
                "reply": bundle.tldr_summary,
                "response": bundle.tldr_summary,
                "can_undo": resp.can_undo,
                "focused_app_id": resp.focused_app_id,
                "disclaimer": {
                    "required": true,
                    "title": bundle.transaction_title,
                    "text": bundle.disclaimer_text,
                    "tldr_collapsed_by_default": true
                },
                "intent": bundle,
                "validation": {
                    "valid": bundle.valid,
                    "patch": {
                        "description": bundle.tldr_summary,
                        "file": bundle.mutations.iter().map(|m| m.file_path.as_str()).collect::<Vec<_>>().join(", "),
                        "diff": bundle.combined_diff,
                        "mutations": bundle.mutations
                    }
                }
            });
            serde_json::to_string(&out).unwrap_or_default()
        } else {
            serde_json::to_string(resp).unwrap_or_default()
        }
    }

    fn print_quickshell_compatible_response(
        resp: &crate::harness::layer4_scheduler::HarnessRouteResponse,
    ) {
        println!("{}", Self::format_quickshell_compatible_json(resp));
    }

    fn handle_apply(home_dir: &str, raw_json: &str) {
        if let Ok(bundle) = serde_json::from_str::<BundledTransactionDiff>(raw_json) {
            match TalentRegistry::apply_bundled_transaction_with_tx(home_dir, &bundle) {
                Ok((msg, tx)) => {
                    let tx_card =
                        crate::harness::layer4_scheduler::TransactionCardInfo::from_executed(&tx);
                    let out = serde_json::json!({
                        "success": true,
                        "message": msg,
                        "can_undo": !tx.files.is_empty(),
                        "transaction": tx_card
                    });
                    println!("{}", serde_json::to_string(&out).unwrap());
                }
                Err(e) => {
                    let out = serde_json::json!({
                        "success": false,
                        "error": e
                    });
                    println!("{}", serde_json::to_string(&out).unwrap());
                }
            }
        } else {
            let out = serde_json::json!({
                "success": false,
                "error": "Ungültiges Transaktions-Format für Apply."
            });
            println!("{}", serde_json::to_string(&out).unwrap());
        }
    }

    fn handle_config_set(home_dir: &str, key: &str, val: &str) {
        let store = MemoryStore::new(home_dir);
        let mut cfg = store.load_config();

        match key {
            "show_routing_telemetry" => {
                cfg.show_routing_telemetry = val == "true" || val == "1";
            }
            "home_server_host" => {
                let trimmed = val.trim();
                if trimmed.is_empty() || trimmed == "local" || trimmed == "127.0.0.1" {
                    cfg.compute_endpoint = ComputeEndpoint::default();
                } else {
                    let (host, port) = if let Some((h, p)) = trimmed.split_once(':') {
                        (h.to_string(), p.parse::<u16>().unwrap_or(11435))
                    } else {
                        (trimmed.to_string(), 11435)
                    };
                    let valid_host = !host.is_empty()
                        && host
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
                    if valid_host {
                        cfg.compute_endpoint = ComputeEndpoint::HomeServerOffload {
                            server_host: host,
                            server_port: port,
                            fallback_local: true,
                        };
                    }
                }
            }
            "add_watched_folder" => {
                let p = val.trim().to_string();
                let is_sensitive = p.contains("..")
                    || p.contains("level0-secrets")
                    || p.starts_with("/etc")
                    || p.contains("/run/agenix")
                    || p.contains(".ssh")
                    || p.contains(".gnupg")
                    || p.contains(".aws")
                    || p.contains(".kube");
                if !p.is_empty()
                    && !is_sensitive
                    && crate::harness::layer5_safety::SafetyCage::classify_path_zone(&p)
                        != crate::harness::layer5_safety::SafetyZone::BlackForbidden
                    && !cfg.watched_folders.contains(&p)
                {
                    cfg.watched_folders.push(p);
                }
            }
            "remove_watched_folder" => {
                let p = val.trim();
                cfg.watched_folders.retain(|f| f != p);
            }
            _ => {}
        }

        store.save_config(&cfg);
        println!("{}", serde_json::json!({ "success": true, "config": cfg }));
    }

    pub fn print_full_status(home_dir: &str) {
        let store = MemoryStore::new(home_dir);
        let cfg = store.load_config();
        let privacy_apps = store.load_privacy_apps();
        let ab_prefs = store.load_ab_preferences();
        let undo_mgr = ZeroCostUndoManager::new(home_dir);
        let undo_history = undo_mgr.load_history();
        let vram = VramHeadroomGuard::probe();
        let runtime = ComputeRuntimeManager::new(cfg.compute_endpoint.clone());
        let models: Vec<serde_json::Value> = default_model_lineup(home_dir)
            .into_iter()
            .map(|m| {
                let desc = m.descriptor();
                let safe_layers = m.compute_safe_gpu_layers(&vram);
                let size_mb = m.file_size_bytes() / (1024 * 1024);
                serde_json::json!({
                    "id": desc.id,
                    "display_name": desc.display_name,
                    "tier": desc.tier,
                    "format": desc.format,
                    "installed": m.exists_on_disk(),
                    "file_size_mb": size_mb,
                    "safe_gpu_layers": safe_layers,
                    "total_layers": desc.total_layers,
                })
            })
            .collect();

        let blocked_ids: Vec<String> = privacy_apps
            .iter()
            .filter(|a| a.blocked)
            .map(|a| a.app_id.clone())
            .collect();
        let focused = PerceptionEngine::probe_focused_window(&blocked_ids);
        let is_blocked = focused
            .as_ref()
            .map(|f| f.is_privacy_blocked)
            .unwrap_or(false);
        let clipboard = PerceptionEngine::probe_clipboard(is_blocked);
        let finished_jobs = store.load_finished_jobs();
        let feedback_entries = FeedbackMemoryStore::new(home_dir).load_summaries();

        let status = serde_json::json!({
            "harness_engine": "balo-hybrid-harness-rs",
            "version": "1.0.0",
            "standby_policy": "100% Reactive Standby (0% Background LLM)",
            "layer1_vram_guard": vram,
            "layer1_models": models,
            "layer2_runtime": runtime.telemetry(),
            "layer3_focused_window": focused,
            "layer3_clipboard": clipboard,
            "layer3_privacy_apps": privacy_apps,
            "layer5_undo_stack_count": undo_history.len(),
            "layer5_last_undo_summary": undo_history.last().map(|u| u.summary.clone()),
            "layer5_landlock_abi": crate::harness::layer5_safety::landlock::probe_abi_version(),
            "layer6_talents": TalentRegistry::core_talents(),
            "layer6_recipe_talents":
                crate::harness::layer6_talents::recipes::catalog_descriptors(home_dir),
            "layer7_ab_preferences": ab_prefs,
            "layer7_feedback_memory": feedback_entries,
            "layer7_finished_jobs": finished_jobs,
            "layer7_config": cfg,
            "layer8_socket_path": Self::resolve_socket_path()
        });

        println!("{}", serde_json::to_string_pretty(&status).unwrap());
    }

    fn run_stdio_daemon(home_dir: &str) {
        let stdin = io::stdin();
        let mut stdout = io::stdout();
        let init_msg = serde_json::json!({
            "id": "init",
            "mode": "init",
            "status": "ready",
            "engine": "balo-hybrid-harness-rs"
        });
        let _ = writeln!(stdout, "{}", init_msg);
        let _ = stdout.flush();

        // `flatten()` auf `lines()` würde bei einem dauerhaft fehlschlagenden
        // Reader endlos weiterlaufen. Bei einem Lesefehler ist der Stream kaputt
        // → sauber abbrechen statt busy-loopen.
        for line in stdin.lock().lines() {
            let Ok(line) = line else {
                eprintln!("stdin read error — stdio daemon ends");
                break;
            };
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(req) = serde_json::from_str::<serde_json::Value>(trimmed) {
                let query = req.get("query").and_then(|v| v.as_str()).unwrap_or("");
                let mode = req.get("mode").and_then(|v| v.as_str()).unwrap_or("route");
                let live_only = mode == "search" || mode == "live-search";
                let resp = CognitiveScheduler::route_and_execute(home_dir, query, live_only);
                let s = Self::format_quickshell_compatible_json(&resp);
                if !s.is_empty() {
                    let _ = writeln!(stdout, "{}", s);
                    let _ = stdout.flush();
                }
            }
        }
    }

    fn run_unix_socket_daemon(home_dir: &str) {
        let sock_path = Self::resolve_socket_path();
        let listener = match crate::engine::ipc::bind_private_unix_listener(Path::new(&sock_path)) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("Konnte Socket {} nicht binden: {}", sock_path, e);
                return;
            }
        };

        // Background Scheduler Ticker: executes due scheduled actions without blocking IPC.
        let ticker_home = home_dir.to_string();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(5));
            let _ = crate::harness::layer6_talents::schedule::tick_due_jobs(&ticker_home);
        });

        for stream in listener.incoming().flatten() {
            let home_clone = home_dir.to_string();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(&stream);
                let mut writer = &stream;
                let mut line = String::new();
                if reader.read_line(&mut line).is_ok() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        return;
                    }
                    let (query, live_only) =
                        if let Ok(req) = serde_json::from_str::<serde_json::Value>(trimmed) {
                            let q = req
                                .get("query")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let m = req.get("mode").and_then(|v| v.as_str()).unwrap_or("route");
                            (q, m == "search" || m == "live-search")
                        } else {
                            (trimmed.to_string(), false)
                        };
                    let resp =
                        CognitiveScheduler::route_and_execute(&home_clone, &query, live_only);
                    let json = Self::format_quickshell_compatible_json(&resp);
                    if !json.is_empty() {
                        let _ = writeln!(writer, "{}", json);
                    }
                }
            });
        }
    }
}
