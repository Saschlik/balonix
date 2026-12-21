//! Post-LLM Tool Call Dispatcher & Multi-Action Engine

use super::helpers::{finalize_response, parse_arrange_window_apps, phrase_telemetry_report};
use super::types::HarnessRouteResponse;
use crate::harness::layer3_perception::{FocusedWindowContext, PerceptionEngine};
use crate::harness::layer5_safety::ZeroCostUndoManager;
use crate::harness::layer6_talents::TalentRegistry;
use crate::harness::layer7_memory::MemoryStore;
use std::time::Instant;

/// Shared read-only hardware telemetry formatter used by both Stage 1 (Zero-LLM)
/// and Stage 3 (`[ACTION:hardware <aspect>]`).
pub(super) fn format_hardware_telemetry_report(home_dir: &str, aspect: &str) -> String {
    match aspect {
        "display" | "monitore" | "screens" => PerceptionEngine::format_monitor_specs_report(),
        "brightness" | "helligkeit" => PerceptionEngine::format_monitor_brightness_report(),
        "temperature" | "temperatur" | "temps" | "sensors" => {
            PerceptionEngine::format_temperature_sensors_report()
        }
        "ram" | "memory" | "arbeitsspeicher" | "cpu" => {
            let vitals = PerceptionEngine::probe_system_vitals(home_dir);
            let procs = if vitals.top_cpu_processes.is_empty() {
                "Keine auffälligen Prozesse".to_string()
            } else {
                vitals.top_cpu_processes.join(", ")
            };
            format!(
                "🧠 **Arbeitsspeicher (RAM):** {}\n\n**CPU-Auslastung:** {}\n\n**Top-Prozesse:** {}",
                vitals.ram_summary, vitals.cpu_load, procs
            )
        }
        "disk" | "storage" | "festplatte" | "speicherplatz" => {
            PerceptionEngine::format_disk_space_report()
        }
        "gpu" => PerceptionEngine::probe_gpu_telemetry()
            .map(|g| format!("🎮 **GPU-Status:** {}", g))
            .unwrap_or_else(|| "🎮 Keine dedizierte GPU gefunden.".to_string()),
        "audio" => {
            let vitals = PerceptionEngine::probe_system_vitals(home_dir);
            format!("🎧 **Audio-Telemetrie:** {}", vitals.pipewire_audio)
        }
        _ => PerceptionEngine::format_monitor_specs_report(),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn dispatch_llm_tool_call(
    t0: Instant,
    home_dir: &str,
    raw_query: &str,
    action_cmd: &str,
    clean_explanation: &str,
    focused: Option<&FocusedWindowContext>,
    show_telemetry: bool,
    has_undo: bool,
    focused_app_id: Option<String>,
    fallback_search_hits: Vec<serde_json::Value>,
    allow_llm_phrasing: bool,
) -> HarnessRouteResponse {
    let cmd_trimmed = action_cmd.trim();
    // Talent-ID → Werkzeugform, bevor irgendein Präfix-Match greift
    // (`apps_media open x` → `app open x`). Geschlossene Übersetzung, kein Raten.
    let canonical =
        crate::harness::layer6_talents::apps::AppIntent::canonicalize_tool_name(cmd_trimmed);
    let cmd_trimmed = canonical.as_deref().unwrap_or(cmd_trimmed);
    let cmd_lower = cmd_trimmed.to_lowercase();

    // 1. Declarative Workstation Capability Recipes (`[ACTION:recipe list|enable <name>|disable <name>]`)
    if cmd_lower == "recipe" || cmd_lower.starts_with("recipe ") {
        let mut parts = cmd_trimmed.split_whitespace();
        let _ = parts.next();
        let sub = parts.next().unwrap_or("list").to_lowercase();
        let rest: String = parts.collect::<Vec<_>>().join(" ");

        if matches!(sub.as_str(), "list" | "status" | "liste") {
            let msg =
                crate::harness::layer6_talents::declarative::list_capability_recipes(home_dir);
            return finalize_response(
                t0,
                3,
                "Stufe 3: LLM Semantic Tool-Call -> Workstation-Rezepte",
                show_telemetry,
                "agent_response",
                msg,
                Vec::new(),
                Vec::new(),
                None,
                None,
                has_undo,
                focused_app_id,
            );
        }

        let (enable, target_query) = match sub.as_str() {
            "enable" | "on" | "activate" | "aktivieren" => (true, rest),
            "disable" | "off" | "deactivate" | "deaktivieren" => (false, rest),
            _ => (true, format!("{} {}", sub, rest).trim().to_string()),
        };

        match crate::harness::layer6_talents::declarative::prepare_recipe_transaction(
            home_dir,
            &target_query,
            enable,
        ) {
            Ok(bundle) => {
                return finalize_response(
                    t0,
                    3,
                    "Stufe 3: LLM Semantic Tool-Call -> Deklaratives Workstation-Rezept",
                    show_telemetry,
                    "intent",
                    bundle.tldr_summary.clone(),
                    Vec::new(),
                    Vec::new(),
                    Some(bundle),
                    None,
                    has_undo,
                    focused_app_id,
                );
            }
            Err(err_msg) => {
                return finalize_response(
                    t0,
                    3,
                    "Stufe 3: LLM Semantic Tool-Call -> Rezept-Diagnose",
                    show_telemetry,
                    "agent_response",
                    err_msg,
                    Vec::new(),
                    Vec::new(),
                    None,
                    None,
                    has_undo,
                    focused_app_id,
                );
            }
        }
    }

    // 2. Declarative Package Installation / Uninstallation (`[ACTION:install <pkg>]`, `[ACTION:uninstall <pkg>]`)
    if cmd_lower.starts_with("install ") || cmd_lower.starts_with("uninstall ") {
        let is_uninst = cmd_lower.starts_with("uninstall ");
        let pkg = cmd_trimmed.split_whitespace().nth(1).unwrap_or("").trim();
        if !pkg.is_empty() {
            let norm_query = if is_uninst {
                format!("deinstalliere {}", pkg)
            } else {
                format!("installiere {}", pkg)
            };
            match TalentRegistry::prepare_bundled_declarative_transaction(
                home_dir,
                &norm_query,
                focused,
            ) {
                Ok(bundle) => {
                    return finalize_response(
                        t0,
                        3,
                        "Stufe 3: LLM Semantic Tool-Call -> Deklarative Sammel-Transaktion",
                        show_telemetry,
                        "intent",
                        bundle.tldr_summary.clone(),
                        Vec::new(),
                        Vec::new(),
                        Some(bundle),
                        None,
                        has_undo,
                        focused_app_id,
                    );
                }
                Err(err_msg) => {
                    return finalize_response(
                        t0,
                        3,
                        "Stufe 3: LLM Semantic Tool-Call -> Safety Cage Diagnose",
                        show_telemetry,
                        "agent_response",
                        err_msg,
                        Vec::new(),
                        Vec::new(),
                        None,
                        None,
                        has_undo,
                        focused_app_id,
                    );
                }
            }
        }
    }

    // 3. Undo / Btrfs Rollback (`[ACTION:undo]`)
    if cmd_lower == "undo" || cmd_lower.starts_with("undo ") {
        let undo_mgr = ZeroCostUndoManager::new(home_dir);
        let msg = match undo_mgr.undo_last() {
            Ok(tx) => format!(
                "↺ Rückgängig gemacht: »{}« ({} Datei(en) per Btrfs-Snapshot wiederhergestellt).",
                tx.summary,
                tx.files.len()
            ),
            Err(e) => e,
        };
        return finalize_response(
            t0,
            3,
            "Stufe 3: LLM Semantic Tool-Call -> Rust Undo-Reflex",
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            !undo_mgr.load_history().is_empty(),
            focused_app_id,
        );
    }

    // 4. Episodic Resume (`[ACTION:resume]`)
    if cmd_lower == "resume" || cmd_lower.starts_with("resume ") {
        let store = MemoryStore::new(home_dir);
        if let Some((target_path, label)) = store.get_last_resume_target() {
            let fname = std::path::Path::new(&target_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&target_path)
                .to_string();
            let is_dir = std::path::Path::new(&target_path).is_dir();
            let mtype = if is_dir {
                "folder"
            } else if target_path.ends_with(".pdf") {
                "pdf"
            } else {
                "code"
            };
            let open_cmd = if mtype == "pdf" {
                vec!["zathura".to_string(), "--".to_string(), target_path.clone()]
            } else {
                vec!["xdg-open".to_string(), target_path.clone()]
            };
            let artifact = serde_json::json!({
                "filename": fname,
                "path": target_path,
                "media_type": mtype,
                "preview_image": "",
                "open_cmd": open_cmd
            });
            let msg = format!(
                "✓ Episodischer Kontext wiederhergestellt: {} (Enter zum Öffnen).",
                label
            );
            return finalize_response(
                t0,
                3,
                "Stufe 3: LLM Semantic Tool-Call -> Episodischer Arbeitskontext",
                show_telemetry,
                "agent_response",
                msg,
                vec![artifact],
                Vec::new(),
                None,
                None,
                has_undo,
                focused_app_id,
            );
        }
    }

    // 5. Perceptual File/Media Search (`[ACTION:search <term>]` or `[ACTION:perceptual_search <term>]`)
    let search_term = if let Some(term) = cmd_trimmed.strip_prefix("search ") {
        Some(term.trim())
    } else if let Some(term) = cmd_trimmed.strip_prefix("SEARCH ") {
        Some(term.trim())
    } else if let Some(term) = cmd_trimmed.strip_prefix("perceptual_search ") {
        let clean = term.trim().strip_prefix("search ").unwrap_or(term.trim());
        Some(clean)
    } else if let Some(term) = cmd_trimmed.strip_prefix("[action:search ") {
        Some(term.trim_end_matches(']').trim())
    } else if let Some(term) = cmd_trimmed.strip_prefix("[action:perceptual_search ") {
        let inner = term.trim_end_matches(']').trim();
        let clean = inner.strip_prefix("search ").unwrap_or(inner);
        Some(clean)
    } else {
        None
    };

    if let Some(term) = search_term {
        let hits = TalentRegistry::execute_perceptual_search(home_dir, term, 12);
        let msg = if hits.is_empty() {
            format!(
                "Keine passenden Dateien oder Medien für »{}« im lokalen Index gefunden.",
                term
            )
        } else {
            format!(
                "{} passende Dateien/Medien für »{}« gefunden.",
                hits.len(),
                term
            )
        };
        let reply = if clean_explanation.is_empty() {
            msg
        } else {
            format!("{}\n\n{}", msg, clean_explanation)
        };
        return finalize_response(
            t0,
            3,
            "Stufe 3: LLM Semantic Tool-Call -> Perzeptuelle Mediensuche",
            show_telemetry,
            "agent_response",
            reply,
            hits,
            Vec::new(),
            None,
            None,
            has_undo,
            focused_app_id,
        );
    }

    // 5b. Wikipedia Knowledge Talent (`[ACTION:wiki <term>]` or `[ACTION:wikipedia <term>]`)
    if cmd_lower.starts_with("wiki ") || cmd_lower.starts_with("wikipedia ") {
        if is_imperative_non_knowledge_query(raw_query) {
            return finalize_response(
                t0,
                3,
                "Stufe 3: System-Aktion ohne passendes Direkt-Werkzeug",
                show_telemetry,
                "agent_response",
                "Ich habe deine Eingabe als System-Aktion verstanden, habe dafür aber aktuell kein passendes Direkt-Werkzeug (kein Wikipedia-Artikel nötig). Du kannst diese Einstellung direkt in Balonix Settings ändern oder den Wunsch konkreter formulieren.".to_string(),
                Vec::new(),
                Vec::new(),
                None,
                None,
                has_undo,
                focused_app_id,
            );
        }
        let term = if let Some(t) = cmd_trimmed.strip_prefix("wikipedia ") {
            t.trim()
        } else if let Some(t) = cmd_trimmed.strip_prefix("wiki ") {
            t.trim()
        } else {
            cmd_trimmed
        };
        // Werkzeug-Schleife: Ein einzelner Auszug beantwortet keine Doppelfrage
        // („Karsten und Carsten") und keinen Vergleich über zwei Gebiete — dem
        // Modell fehlt jeweils die zweite Hälfte. In der Schleife fordert es
        // fehlende Gegenstände selbst nach, bis es antworten kann. Die Runden-
        // grenze steht im Modul, das Urteil über den Inhalt beim Modell.
        if let Some(answer) = super::tool_loop::encyclopedia_loop(home_dir, raw_query, term) {
            let mut resp = finalize_response(
                t0,
                3,
                "Stufe 3: Werkzeug-Schleife (Enzyklopädie)",
                show_telemetry,
                "agent_response",
                answer.text,
                Vec::new(),
                Vec::new(),
                None,
                None,
                has_undo,
                focused_app_id,
            );
            resp.sources = answer.sources;
            return resp;
        }

        // Kein Artikel für den ersten Begriff: Dann war die Werkzeugwahl
        // geraten, und das Talent meldet es.
        let (msg, sources) = match TalentRegistry::execute_wikipedia_knowledge(home_dir, term) {
            Ok(answer) => (answer.text, answer.source.into_iter().collect()),
            Err(e) => (e, Vec::new()),
        };
        let mut resp = finalize_response(
            t0,
            3,
            "Stufe 3: LLM Semantic Tool-Call -> Wikipedia Enzyklopädie-Wissen",
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            focused_app_id,
        );
        // Attribution als eigenes Feld — nicht als Textzeile am Antwortende.
        // Die Liste kommt aus dem Abgleich und enthält jede belegende Quelle.
        resp.sources = sources;
        return resp;
    }

    // 6. Hardware & System Telemetry (`[ACTION:hardware <display|ram|disk|gpu|audio>]`)
    if cmd_lower.starts_with("hardware") {
        let parts: Vec<&str> = cmd_trimmed.split_whitespace().collect();
        let sub = parts.get(1).copied().unwrap_or("display").to_lowercase();
        let msg = format_hardware_telemetry_report(home_dir, sub.as_str());
        let msg = if !clean_explanation.is_empty() {
            format!("{}\n\n{}", msg, clean_explanation)
        } else if allow_llm_phrasing {
            phrase_telemetry_report(home_dir, &msg, raw_query)
        } else {
            msg
        };
        return finalize_response(
            t0,
            3,
            "Stufe 3: LLM Semantic Tool-Call -> Hardware-Telemetrie",
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            focused_app_id,
        );
    }

    // 6b. Silent Hardware Doctor (`[ACTION:doctor <audio|screenshare|status>]`)
    if cmd_lower.starts_with("doctor") {
        let query = cmd_trimmed
            .strip_prefix("doctor")
            .unwrap_or("status")
            .trim();
        let query_str = if query.is_empty() { "status" } else { query };
        let msg = TalentRegistry::execute_doctor(query_str)
            .unwrap_or_else(|e| format!("Fehler bei der Diagnose: {}", e));
        return finalize_response(
            t0,
            3,
            "Stufe 3: LLM Semantic Tool-Call -> Balo Silent Hardware Doctor",
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            focused_app_id,
        );
    }

    // 7. Arrange Windows Tool Calls (`[ACTION:arrange <app_a> | <app_b>]` or `[ACTION:arrange_windows ...]`)
    if cmd_lower.starts_with("arrange") {
        let rest = if let Some(r) = cmd_trimmed.strip_prefix("arrange ") {
            r
        } else if let Some(r) = cmd_trimmed.strip_prefix("arrange_windows ") {
            r
        } else {
            cmd_trimmed.strip_prefix("arrange").unwrap_or("")
        };
        let (app_a, app_b) = if rest.contains('|') {
            let parts: Vec<&str> = rest.split('|').map(|s| s.trim()).collect();
            (
                parts[0].to_string(),
                parts.get(1).copied().unwrap_or("").to_string(),
            )
        } else if let Some(pair) = parse_arrange_window_apps(rest) {
            pair
        } else {
            let tokens: Vec<&str> = rest.split_whitespace().collect();
            if tokens.len() >= 2 {
                (tokens[0].to_string(), tokens[1].to_string())
            } else {
                ("".to_string(), "".to_string())
            }
        };

        if !app_a.is_empty() && !app_b.is_empty() {
            let msg = match TalentRegistry::execute_arrange_windows(&app_a, &app_b) {
                Ok(m) => m,
                Err(e) => format!("ℹ️ Niri Fenster-Arrangement: {}", e),
            };
            return finalize_response(
                t0,
                3,
                "Stufe 3: LLM Semantic Tool-Call -> Niri Fenster-Arrangement",
                show_telemetry,
                "agent_response",
                msg,
                Vec::new(),
                Vec::new(),
                None,
                None,
                has_undo,
                focused_app_id,
            );
        }
    }

    // 7b. Erweiterte System-, Dokument-, Konnektivitäts-, Kalender- & Kreativ-Talente
    if let Some((label, res)) =
        try_dispatch_extended_talent(home_dir, raw_query, cmd_trimmed, focused)
    {
        let msg = match res {
            Ok(m) => m,
            Err(e) => format!("ℹ️ {}", e),
        };
        return finalize_response(
            t0,
            3,
            &format!("Stufe 3: LLM Semantic Tool-Call -> {}", label),
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            focused_app_id,
        );
    }

    // 8. App- & Medien-Steuerung (`[ACTION:app close|kill <name>]`, `[ACTION:media <verb>]`,
    // `[ACTION:spotify <suchbegriff>]`) — geparst in den typisierten `AppIntent` (ADR-0015 Schritt 5).
    let app_media = if cmd_lower.starts_with("app ")
        || cmd_lower.starts_with("media ")
        || cmd_lower == "spotify"
        || cmd_lower.starts_with("spotify ")
    {
        let label = if cmd_lower.starts_with("app ") {
            "App-Steuerung"
        } else if cmd_lower.starts_with("media ") {
            "Medien-Steuerung (MPRIS)"
        } else {
            "Spotify-Musiksuche"
        };
        let res = crate::harness::layer6_talents::apps::AppIntent::parse_tool(cmd_trimmed)
            .and_then(|intent| TalentRegistry::execute_app_intent(&intent));
        Some((label, res))
    } else {
        None
    };
    if let Some((label, res)) = app_media {
        let msg = match res {
            Ok(m) => m,
            Err(e) => format!("ℹ️ {}", e),
        };
        return finalize_response(
            t0,
            3,
            &format!("Stufe 3: LLM Semantic Tool-Call -> {}", label),
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            focused_app_id,
        );
    }

    // 8b. Zeitplaner & Timer (`[ACTION:schedule add|daily|list|cancel ...]`)
    if cmd_lower == "schedule" || cmd_lower.starts_with("schedule ") {
        let msg = match TalentRegistry::execute_schedule(home_dir, cmd_trimmed) {
            Ok(m) => m,
            Err(e) => format!("ℹ️ Zeitplaner: {}", e),
        };
        return finalize_response(
            t0,
            3,
            "Stufe 3: LLM Semantic Tool-Call -> Zeitplaner",
            show_telemetry,
            "agent_response",
            msg,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            focused_app_id,
        );
    }

    // 9. Studio & Media / Spatial Niri / Flow-Protection / Project-Graph Actions
    let exec_res = if cmd_trimmed.starts_with("spatial_workspace")
        || cmd_trimmed.starts_with("[action:spatial_workspace")
    {
        TalentRegistry::execute_spatial_workspace(home_dir, cmd_trimmed)
    } else if cmd_trimmed.starts_with("flow_protection")
        || cmd_trimmed.starts_with("[action:flow_protection")
        || cmd_trimmed.starts_with("flow ")
    {
        TalentRegistry::execute_flow_protection(home_dir, cmd_trimmed)
    } else if cmd_trimmed.starts_with("project_graph")
        || cmd_trimmed.starts_with("[action:project_graph")
    {
        TalentRegistry::execute_project_graph(home_dir, cmd_trimmed)
    } else if cmd_trimmed.starts_with("window") || cmd_trimmed.starts_with("[action:window") {
        TalentRegistry::execute_spatial_niri(cmd_trimmed, focused)
    } else {
        TalentRegistry::execute_studio_media(home_dir, cmd_trimmed)
            .or_else(|_| TalentRegistry::execute_spatial_niri(cmd_trimmed, focused))
            .or_else(|_| TalentRegistry::execute_spatial_workspace(home_dir, cmd_trimmed))
            .map_err(|_| {
                format!(
                    "Unbekanntes Werkzeug »{}« — keine Aktion ausgeführt.",
                    cmd_trimmed
                )
            })
    };

    let reply = match exec_res {
        Ok(exec_msg) => {
            if clean_explanation.is_empty() {
                exec_msg
            } else {
                format!("{}\n\n{}", clean_explanation, exec_msg)
            }
        }
        Err(err_msg) => {
            if clean_explanation.is_empty() {
                format!("Fehler bei Ausführung von »{}«: {}", cmd_trimmed, err_msg)
            } else {
                format!(
                    "{}\n\n(Hinweis: Ausführung von »{}« schlug fehl: {})",
                    clean_explanation, cmd_trimmed, err_msg
                )
            }
        }
    };

    finalize_response(
        t0,
        3,
        "Stufe 3: Deep Reasoning (On-Demand)",
        show_telemetry,
        "agent_response",
        reply,
        fallback_search_hits,
        Vec::new(),
        None,
        None,
        has_undo,
        focused_app_id,
    )
}

mod extended;
use extended::try_dispatch_extended_talent;
pub use extended::{dispatch_multi_action, execute_by_talent_id};

/// Closed-class imperative command guard (ADR-0015): prevents desktop action commands
/// from hallucinating unrelated Wikipedia articles when an LLM picks `[ACTION:wiki ...]`.
pub(super) fn is_imperative_non_knowledge_query(raw_query: &str) -> bool {
    let q_low = raw_query.trim().to_lowercase();
    if q_low.is_empty() {
        return false;
    }
    let has_knowledge_cue = [
        "wiki",
        "wikipedia",
        "erkläre",
        "erklaere",
        "was ist",
        "wer war",
        "wer ist",
        "definition",
        "explain",
        "who is",
        "what is",
    ]
    .iter()
    .any(|c| q_low.contains(c));
    if has_knowledge_cue {
        return false;
    }
    [
        "mache ",
        "mach ",
        "stelle ",
        "stell ",
        "schalte ",
        "schalt ",
        "aktiviere ",
        "deaktiviere ",
        "ändere ",
        "aendere ",
        "setze ",
        "öffne ",
        "oeffne ",
        "schließe ",
        "schliesse ",
        "schiebe ",
        "verschiebe ",
        "turn ",
        "set ",
        "switch ",
        "enable ",
        "disable ",
        "move ",
    ]
    .iter()
    .any(|v| q_low.starts_with(v))
}

#[cfg(test)]
mod tests {
    use super::is_imperative_non_knowledge_query;

    #[test]
    fn blocks_imperative_actions_from_wiki_but_allows_real_knowledge_queries() {
        assert!(is_imperative_non_knowledge_query(
            "mache meine eingabe anders"
        ));
        assert!(is_imperative_non_knowledge_query(
            "schiebe fenster nach links"
        ));
        assert!(!is_imperative_non_knowledge_query("was ist Linux"));
        assert!(!is_imperative_non_knowledge_query("erkläre mir Wayland"));
        assert!(!is_imperative_non_knowledge_query("wiki NixOS"));
    }
}
