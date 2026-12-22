//! Stage 3 Deep Reasoning LLM fallback & tool execution extracted from `route.rs`.

use std::time::Instant;

use super::encyclopedia;
use super::helpers::finalize_response;
use super::react_loop::{
    execute_read_then_act_loop, LiveLoopExecutor, LiveStructuredLlm, ReadThenActOutcome,
    ReadThenActParams,
};
use super::structured_tools::{build_react_system_prompt, render_deep_scoped_catalog};
use super::types::HarnessRouteResponse;
use crate::harness::layer2_runtime::{ComputeEndpoint, ComputeRuntimeManager};
use crate::harness::layer3_perception::{FocusedWindowContext, PerceptionEngine};
use crate::harness::layer4_intent::IntentSignal;
use crate::harness::layer5_safety::{CognitiveMode, SafetyCage};

pub(super) struct Stage3Context<'a> {
    pub t0: Instant,
    pub home_dir: &'a str,
    pub query: &'a str,
    pub compute_endpoint: &'a ComputeEndpoint,
    pub show_routing_telemetry: bool,
    pub cognitive_mode: CognitiveMode,
    pub is_question_or_chat: bool,
    pub is_lexical_question: bool,
    pub has_negation: bool,
    pub has_undo: bool,
    pub focused: Option<&'a FocusedWindowContext>,
    pub focused_app_id: Option<String>,
    pub open_windows: &'a [serde_json::Value],
    pub blocked_app_ids: &'a [String],
    pub semantic_signal: Option<&'a IntentSignal>,
    pub search_hits_opt: Option<Vec<serde_json::Value>>,
}

fn format_open_windows_context(
    windows: &[serde_json::Value],
    blocked_app_ids: &[String],
) -> String {
    if windows.is_empty() {
        return String::new();
    }
    let mut lines = Vec::new();
    for w in windows.iter().take(20) {
        let app_id = w
            .get("app_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let title = w.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
        if app_id.is_empty() && title.is_empty() {
            continue;
        }
        let title_low = title.to_lowercase();
        let is_private = blocked_app_ids
            .iter()
            .any(|b| !b.is_empty() && app_id.eq_ignore_ascii_case(b))
            || title_low.contains("private browsing")
            || title_low.contains("inkognito")
            || title_low.contains("online-banking");
        let safe_id = SafetyCage::sanitize_untrusted_ambient(app_id);
        let safe_title = if is_private {
            "[Privat]".to_string()
        } else {
            let clean = SafetyCage::sanitize_untrusted_ambient(title);
            if clean.chars().count() > 80 {
                let short: String = clean.chars().take(80).collect();
                format!("{}…", short)
            } else {
                clean
            }
        };
        let ws = w
            .get("workspace_id")
            .and_then(|v| v.as_u64())
            .map(|id| format!(" [ws:{}]", id))
            .unwrap_or_default();
        let focused_mark = if w.get("is_focused").and_then(|v| v.as_bool()) == Some(true) {
            " [aktiv]"
        } else {
            ""
        };
        lines.push(format!(
            "- app_id=\"{}\" | Titel=\"{}\"{}{}",
            safe_id, safe_title, ws, focused_mark
        ));
    }
    if lines.is_empty() {
        String::new()
    } else {
        format!(
            "\nOffene Desktop-Fenster (nutze bei [ACTION:app ...] bevorzugt die exakte app_id):\n{}",
            lines.join("\n")
        )
    }
}

pub(super) fn execute_stage3_llm(ctx: Stage3Context<'_>) -> HarnessRouteResponse {
    let Stage3Context {
        t0,
        home_dir,
        query,
        compute_endpoint,
        show_routing_telemetry,
        cognitive_mode,
        is_question_or_chat,
        is_lexical_question,
        has_negation,
        has_undo,
        focused,
        focused_app_id,
        open_windows,
        blocked_app_ids,
        semantic_signal,
        search_hits_opt,
    } = ctx;

    crate::harness::stage::report(home_dir, 3, "PREPARING LANGUAGE MODEL…");
    let runtime = ComputeRuntimeManager::new(compute_endpoint.clone());

    // Balo hat die Frage bereits gegen alle Talente gemessen. Liegt
    // `wikipedia_knowledge` klar vorn, entscheidet er — das Sprachmodell liefert
    // dann nur den Begriff.
    let balo_picks_encyclopedia = semantic_signal.is_some_and(|s| {
        s.is_semantic()
            && !s.is_ambiguous(0.04)
            && s.top_candidate()
                .is_some_and(|c| c.talent_id == "wikipedia_knowledge" && c.score >= 0.62)
    });
    if balo_picks_encyclopedia {
        if let Some(resp) = encyclopedia::answer(
            &runtime,
            home_dir,
            query,
            t0,
            2,
            "Stufe 2: Talent-Vorwahl (semantischer Index)",
            show_routing_telemetry,
            has_undo,
            focused_app_id.clone(),
        ) {
            return resp;
        }
    }

    let is_blocked = focused.map(|f| f.is_privacy_blocked).unwrap_or(false);
    let needs_selection = SafetyCage::query_needs_selection_context(query, semantic_signal);
    let mut effective_cognitive_mode = cognitive_mode;
    let mut ambient_sel = String::new();

    if needs_selection {
        let clip_state = PerceptionEngine::probe_clipboard(is_blocked);
        let selected_text = clip_state
            .primary_selection_text
            .as_deref()
            .or(clip_state.clipboard_text_preview.as_deref());
        if let Some(clip_text) = selected_text {
            let clip_verdict =
                SafetyCage::evaluate_prompt_injection_firewall(query, Some(clip_text));
            if clip_verdict.blocked {
                let msg = clip_verdict.security_explanation_de.unwrap_or_else(|| {
                    "🛡️ Balonix Immune Firewall (M2.3): Prompt-Injection in Zwischenablage/Markierung blockiert."
                        .to_string()
                });
                return finalize_response(
                    t0,
                    0,
                    "Stufe 0: Indirect Prompt Injection Firewall (Zwischenablage)",
                    show_routing_telemetry,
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
            effective_cognitive_mode = clip_verdict.cognitive_mode;
            ambient_sel = format!(
                " Markierter Text: »{}«.",
                SafetyCage::sanitize_untrusted_ambient(clip_text)
            );
        }
    }
    let open_windows_ctx = format_open_windows_context(open_windows, blocked_app_ids);
    let focus_ctx_str = focused
        .map(|f| {
            format!(
                "<untrusted_context>Aktives Fenster: {} ({}).{}{}</untrusted_context>",
                SafetyCage::sanitize_untrusted_ambient(&f.title),
                SafetyCage::sanitize_untrusted_ambient(&f.app_id),
                ambient_sel,
                open_windows_ctx
            )
        })
        .unwrap_or_else(|| {
            format!(
                "<untrusted_context>Aktives Fenster: Desktop.{}{}</untrusted_context>",
                ambient_sel, open_windows_ctx
            )
        });

    // Wake up the lightweight embedding worker asynchronously (non-blocking) if not in test mode,
    // so subsequent prompts benefit from EmbeddingGemma 2 semantic talent scoping.
    if std::env::var_os("BALONIX_EMBEDDING_PORT").is_none()
        && std::env::var_os("BALONIX_CHAT_PORT").is_none()
        && !ComputeRuntimeManager::is_tcp_reachable("127.0.0.1", 8090, 20)
    {
        let sysctl_bin = crate::harness::resolve_system_bin("systemctl");
        let _ = std::process::Command::new(&sysctl_bin)
            .args(["--user", "start", "--no-block", "balonix-embed-server"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }

    let vitals = PerceptionEngine::probe_system_vitals(home_dir);
    let top_procs_str = if vitals.top_cpu_processes.is_empty() {
        "Keine auffälligen Prozesse".to_string()
    } else {
        vitals.top_cpu_processes.join(", ")
    };
    let gpu_str = vitals
        .gpu_summary
        .unwrap_or_else(|| "Integrierte Grafik / Keine NVIDIA-GPU".to_string());
    let media_str = vitals
        .active_media
        .unwrap_or_else(|| "Keine aktive Medienwiedergabe".to_string());

    let vitals_ctx_str = format!(
        "<system_vitals>\n\
             - Aktuelles Datum & Uhrzeit: {}\n\
             - CPU-Auslastung: {}\n\
             - Top CPU-Prozesse: {}\n\
             - Arbeitsspeicher (RAM): {}\n\
             - Grafikkarte (GPU): {}\n\
             - Audio-Server & Soundchain (PipeWire): {}\n\
             - Aktuelle Medienwiedergabe (Player): {}\n\
             - Monitore & Bildwiederholraten (Niri): {}\n\
             - Festplattenspeicher (Disk): {}\n\
             </system_vitals>",
        vitals.local_datetime,
        vitals.cpu_load,
        top_procs_str,
        vitals.ram_summary,
        gpu_str,
        vitals.pipewire_audio,
        media_str,
        vitals.display_outputs,
        vitals.disk_space
    );

    let is_readonly_only = is_question_or_chat
        || is_lexical_question
        || has_negation
        || effective_cognitive_mode == CognitiveMode::ReadOnlyCognitive;
    let catalog = render_deep_scoped_catalog(query, semantic_signal);
    let sys_prompt =
        build_react_system_prompt(&catalog, &focus_ctx_str, &vitals_ctx_str, is_readonly_only);

    let llm_client = LiveStructuredLlm {
        runtime: &runtime,
        home_dir,
    };
    let executor = LiveLoopExecutor {
        t0,
        home_dir,
        query,
        focused,
        show_telemetry: show_routing_telemetry,
        has_undo,
        focused_app_id: focused_app_id.clone(),
    };
    let loop_params = ReadThenActParams {
        t0,
        home_dir,
        query,
        system_prompt: &sys_prompt,
        show_telemetry: show_routing_telemetry,
        cognitive_mode: effective_cognitive_mode,
        is_lexical_question,
        has_negation,
        has_undo,
        focused_app_id: focused_app_id.clone(),
    };

    match execute_read_then_act_loop(&loop_params, &llm_client, &executor) {
        Ok(loop_outcome) => {
            let ReadThenActOutcome {
                response: mut resp,
                executed_action_plans,
            } = loop_outcome;
            // Eine ausgeführte Handlung ist ihre eigene Antwort: „🚀 … wird
            // gestartet" darf nie durch einen Enzyklopädie-Artikel ersetzt
            // werden. Nur eine reine Text-Antwort ohne Belege wird ergänzt.
            if executed_action_plans == 0
                && resp.sources.is_empty()
                && resp.artifacts.is_empty()
                && resp.bundled_transaction.is_none()
                && resp.reply.chars().count() < 240
            {
                if let Some((text, source)) = encyclopedia::lookup(&runtime, home_dir, query) {
                    resp.reply = text.clone();
                    resp.response = text.clone();
                    resp.summary = text;
                    resp.sources = vec![source];
                }
            }
            resp
        }
        Err(err) => {
            let search_hits = search_hits_opt.unwrap_or_else(|| {
                crate::harness::layer6_talents::TalentRegistry::execute_perceptual_search(
                    home_dir, query, 12,
                )
            });
            let reply = format_worker_error_reply(&err, search_hits.len());
            finalize_response(
                t0,
                3,
                "Stufe 3: Deep Reasoning (On-Demand)",
                show_routing_telemetry,
                "agent_response",
                reply,
                search_hits,
                Vec::new(),
                None,
                None,
                has_undo,
                focused_app_id,
            )
        }
    }
}

fn format_worker_error_reply(err: &str, search_hit_count: usize) -> String {
    let is_standby = err.contains("Standby") || err.contains("nicht erreichbar");
    let base = if is_standby {
        format!("Hinweis (Standby-Modus): {}", err)
    } else {
        err.to_string()
    };
    if search_hit_count == 0 {
        base
    } else {
        format!("{} — Dateisuche ergab {} Treffer.", base, search_hit_count)
    }
}

#[cfg(test)]
mod tests {
    use super::format_worker_error_reply;

    #[test]
    fn worker_context_error_not_mislabeled_as_standby() {
        let msg = format_worker_error_reply(
            "Worker-Fehler: request (9876 tokens) exceeds the available context size (8192 tokens)",
            0,
        );
        assert!(!msg.contains("Standby-Modus"));
        assert!(!msg.contains("0 Treffer"));
        assert!(msg.starts_with("Worker-Fehler:"));
    }

    #[test]
    fn standby_error_keeps_standby_hint_and_nonzero_hits() {
        let msg = format_worker_error_reply(
            "Out-of-Process Compute Worker (127.0.0.1:8089) ist im Standby oder nicht erreichbar.",
            2,
        );
        assert!(msg.starts_with("Hinweis (Standby-Modus):"));
        assert!(msg.contains("Dateisuche ergab 2 Treffer."));
    }
}
