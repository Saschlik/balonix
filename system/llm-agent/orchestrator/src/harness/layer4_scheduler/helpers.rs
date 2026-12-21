//! Cognitive Scheduler Helper & Formatting Functions

use super::types::{AbChoiceOption, HarnessRouteResponse};
use crate::harness::layer2_runtime::ComputeRuntimeManager;
use crate::harness::layer6_talents::BundledTransactionDiff;
use crate::harness::layer7_memory::MemoryStore;
use std::time::Instant;

/// Extract every `[ACTION:...]` tag from an LLM response, in order.
///
/// The LLM is the planner: it may emit several tool calls for one compound
/// request. Balo is the executor: it runs them sequentially and stops at the
/// first failure, so a half-applied plan never looks like a success.
pub fn parse_action_tags(response: &str) -> Vec<(String, String)> {
    const TAG: &str = "[ACTION:";
    let mut out = Vec::new();
    let mut rest = response;

    while let Some(start) = rest.find(TAG) {
        let after = &rest[start + TAG.len()..];
        let Some(end) = after.find(']') else {
            break;
        };
        let cmd = after[..end].trim().to_string();
        let tail = &after[end + 1..];
        let next = tail.find(TAG).unwrap_or(tail.len());
        let explanation = tail[..next].trim().to_string();
        if !cmd.is_empty() {
            out.push((cmd, explanation));
        }
        rest = &tail[next..];
    }

    out
}

/// Read-only tools may run even for pure how-to/why questions.
pub fn is_readonly_tool(action_cmd: &str) -> bool {
    let cmd_low = action_cmd.trim().to_lowercase();
    cmd_low.starts_with("search ")
        || cmd_low.starts_with("hardware")
        || cmd_low.starts_with("doctor")
        || cmd_low.starts_with("system ")
        || cmd_low == "project_graph status"
        || cmd_low.starts_with("project_graph related ")
        || cmd_low == "flow_protection status"
        || cmd_low.starts_with("wiki ")
        || cmd_low.starts_with("wikipedia ")
        || cmd_low == "wiki"
        || cmd_low == "wikipedia"
        || cmd_low == "schedule"
        || cmd_low.starts_with("schedule list")
        || cmd_low.starts_with("schedule status")
        || cmd_low == "clipboard"
        || cmd_low == "clipboard read"
        || cmd_low == "clipboard get"
        || cmd_low == "document_clipboard"
        || cmd_low == "document_clipboard read"
        || cmd_low == "document_clipboard get"
        || cmd_low.starts_with("document_clipboard search ")
        || cmd_low.starts_with("document_clipboard find ")
        || cmd_low.starts_with("document_clipboard list")
        || cmd_low.starts_with("file read ")
        || cmd_low.starts_with("summarize ")
        || cmd_low == "audio output"
        || cmd_low == "audio output list"
        || cmd_low == "audio output status"
        || cmd_low == "audio surround"
        || cmd_low == "audio surround list"
        || cmd_low == "audio surround status"
        || cmd_low == "bluetooth"
        || cmd_low == "bluetooth status"
        || cmd_low == "network"
        || cmd_low == "network status"
        || cmd_low == "network vpn"
        || cmd_low == "network vpn status"
        || cmd_low == "calendar"
        || (cmd_low.starts_with("calendar ") && !cmd_low.starts_with("calendar add "))
        || cmd_low == "note"
        || cmd_low == "note list"
        || cmd_low == "notes"
        || cmd_low.starts_with("note read ")
        || cmd_low.starts_with("web read ")
        || cmd_low == "scene"
        || cmd_low == "scene list"
        || cmd_low == "scene status"
        || cmd_low == "scenes"
        || cmd_low == "szene"
        || cmd_low == "szenen"
        || cmd_low == "recipe"
        || cmd_low == "recipe list"
        || cmd_low == "recipe status"
        || cmd_low == "organize"
        || cmd_low.starts_with("organize preview ")
        || cmd_low == "vision"
        || cmd_low.starts_with("vision ")
        || cmd_low.starts_with("pdf ocr ")
        || cmd_low.starts_with("design contrast ")
        || cmd_low.starts_with("design exif ")
        || cmd_low == "design fonts"
        || cmd_low.starts_with("design fonts ")
        || cmd_low == "storage"
        || cmd_low.starts_with("storage top")
        || cmd_low.starts_with("storage duplicates")
        || cmd_low.starts_with("calc ")
        || cmd_low == "timer"
        || cmd_low == "timer status"
        || cmd_low == "timer report"
        || cmd_low.starts_with("timer report ")
        || cmd_low == "clock"
        || cmd_low == "clock status"
        || cmd_low == "vault"
        || cmd_low == "vault history"
        || cmd_low.starts_with("vault history ")
        || cmd_low == "vault snippet list"
        || cmd_low == "timetravel"
        || cmd_low == "timetravel status"
        || cmd_low == "timetravel list"
        || cmd_low.starts_with("timetravel list ")
        || cmd_low == "blender status"
        || cmd_low == "obs status"
        || cmd_low == "plumber"
        || cmd_low == "plumber status"
        || cmd_low == "plumber ports"
        || cmd_low.starts_with("plumber preview ")
        || cmd_low == "factotum"
        || cmd_low == "factotum status"
        || cmd_low == "factotum list"
        || cmd_low == "factotum audit"
        || cmd_low.starts_with("factotum audit ")
        || cmd_low.starts_with("factotum verify ")
        || cmd_low == "venti"
        || cmd_low == "venti status"
        || cmd_low == "venti list"
        || cmd_low.starts_with("venti list ")
        || cmd_low.starts_with("venti search ")
        || cmd_low.starts_with("venti diff ")
        || cmd_low == "venti verify"
        || cmd_low.starts_with("pdf info ")
        || cmd_low.starts_with("design inspect ")
}

/// worker is already warm — a telemetry answer must never block on a cold
/// model start. Falls back to the raw report on any error.
pub fn phrase_telemetry_report(home_dir: &str, raw_report: &str, user_query: &str) -> String {
    let store = MemoryStore::new(home_dir);
    let cfg = store.load_config();
    let runtime = ComputeRuntimeManager::new(cfg.compute_endpoint.clone());
    let (host, port) = runtime.resolve_worker_target();

    if !ComputeRuntimeManager::is_tcp_reachable(&host, port, 150) {
        return raw_report.to_string();
    }

    let system_prompt = "Du bist Balo, der lokale KI-Assistent von BalonixOS. \
        Formuliere die folgenden Messwerte in ein bis zwei kurzen, freundlichen Sätzen. \
        Übernimm alle Zahlen exakt so, wie sie dastehen — erfinde keine Werte, runde nicht und lasse keine Zahl weg. \
        Antworte in der Sprache, in der der Benutzer geschrieben hat. \
        Verwende die in der Zielsprache übliche informelle Anrede (z. B. »du« im Deutschen, »you« im Englischen, »ты« im Russischen); niemals eine förmliche Anrede. \
        Keine Aufzählung, keine Überschriften, keine Emojis am Zeilenanfang.";
    let user_prompt = format!(
        "Messwerte:\n{}\n\nFrage des Benutzers: {}",
        raw_report, user_query
    );

    match runtime.invoke_on_demand_llm(home_dir, system_prompt, &user_prompt, 220) {
        Ok(answer) if !answer.trim().is_empty() => answer.trim().to_string(),
        _ => raw_report.to_string(),
    }
}

/// Checks if a query contains compound requests across MULTIPLE distinct talents
/// (e.g. Niri window control + Audio/Media), which cannot be served by a single fast-path
/// and must be routed to Stage 3 (Gemma 4 LLM) for coordinated multi-tool reasoning.
pub fn is_multi_talent_compound(q_lower: &str) -> bool {
    let has_conjunction = q_lower.contains(" und ")
        || q_lower.contains(" oder ")
        || q_lower.contains(" danach ")
        || q_lower.contains(" dann ");

    if !has_conjunction {
        return false;
    }

    // Check distinct talent domains:
    let has_niri =
        q_lower.contains("fenster") || q_lower.contains("spalte") || q_lower.contains("workspace");

    let has_studio = q_lower.contains("lautstärke")
        || q_lower.contains("lauter")
        || q_lower.contains("leiser")
        || q_lower.contains("ton")
        || q_lower.contains("stumm")
        || q_lower.contains("spotify")
        || q_lower.contains("musik")
        || q_lower.contains("song")
        || q_lower.contains("nachtlicht")
        || q_lower.contains("blaulicht")
        || q_lower.contains("wärmer")
        || q_lower.contains("kälter")
        || q_lower.contains("theme")
        || q_lower.contains("wallpaper");

    let has_pkg = q_lower.contains("installier")
        || q_lower.contains("deinstallier")
        || q_lower.contains("paket");

    let has_search = q_lower.contains("suche") || q_lower.contains("finde");

    let mut count = 0;
    if has_niri {
        count += 1;
    }
    if has_studio {
        count += 1;
    }
    if has_pkg {
        count += 1;
    }
    if has_search {
        count += 1;
    }

    count >= 2
}

/// Erkennt zusammengesetzte Anweisungen mit mehreren Zielwerten oder Monitorgruppen
/// innerhalb desselben Talents (z. B. „hochkant 20% und horizontal 80%"), damit
/// ein Stufe-1-Schnellreflex niemals den zweiten Teil verschluckt.
pub fn is_multi_clause_compound(q_lower: &str) -> bool {
    let has_conjunction = q_lower.contains(" und ")
        || q_lower.contains(" sowie ")
        || q_lower.contains(" danach ")
        || q_lower.contains(" dann ")
        || q_lower.contains(", ");
    if !has_conjunction {
        return false;
    }

    let numeric_tokens = q_lower
        .split(|c: char| !c.is_ascii_digit())
        .filter(|t| !t.is_empty())
        .count();
    if numeric_tokens >= 2 {
        return true;
    }

    let orientation_words = [
        "hochkant",
        "portrait",
        "vertikal",
        "vertical",
        "senkrecht",
        "horizontal",
        "querformat",
        "landscape",
        "waagerecht",
    ];
    let orient_hits = orientation_words
        .iter()
        .filter(|w| q_lower.contains(**w))
        .count();
    orient_hits >= 2
}

/// Parse conversational side-by-side window arrangement:
/// e.g. "kannst du antigravity links und zen browser rechts platzieren" -> ("antigravity", "zen browser")
pub fn parse_arrange_window_apps(query: &str) -> Option<(String, String)> {
    let q_low = query.to_lowercase();
    let links_pos = q_low.find("links")?;
    let rechts_pos = q_low.find("rechts")?;

    let (left_raw, right_raw) = if links_pos < rechts_pos {
        let left_part = &query[..links_pos];
        let after_links = &query[links_pos + 5..rechts_pos];
        (left_part, after_links)
    } else {
        let right_part = &query[..rechts_pos];
        let after_rechts = &query[rechts_pos + 6..links_pos];
        (after_rechts, right_part)
    };

    let clean_tokens = |s: &str| -> String {
        s.split(|c: char| !c.is_alphanumeric() && c != '.' && c != '-' && c != '_')
            .filter(|w| {
                let w_low = w.to_lowercase();
                ![
                    "kannst",
                    "kannste",
                    "kann",
                    "du",
                    "bitte",
                    "mal",
                    "platziere",
                    "platzieren",
                    "arrangiere",
                    "arrangieren",
                    "pack",
                    "packe",
                    "und",
                    "den",
                    "die",
                    "das",
                    "ein",
                    "eine",
                    "einen",
                    "auf",
                    "in",
                    "spalte",
                    "fenster",
                    "anwendung",
                    "app",
                ]
                .contains(&w_low.as_str())
            })
            .collect::<Vec<_>>()
            .join(" ")
            .trim()
            .to_string()
    };

    let left_app = clean_tokens(left_raw);
    let right_app = clean_tokens(right_raw);

    if !left_app.is_empty() && !right_app.is_empty() {
        Some((left_app, right_app))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
pub fn finalize_response(
    t0: Instant,
    stage: u8,
    stage_name: &str,
    show_telemetry: bool,
    resp_type: &str,
    summary_or_reply: String,
    artifacts: Vec<serde_json::Value>,
    ab_choices: Vec<AbChoiceOption>,
    bundled_transaction: Option<BundledTransactionDiff>,
    pain_memory_chip: Option<String>,
    can_undo: bool,
    focused_app_id: Option<String>,
) -> HarnessRouteResponse {
    let elapsed_ms = (t0.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
    let final_text = if show_telemetry && !summary_or_reply.is_empty() {
        format!(
            "[{} • {:.2} ms]\n{}",
            stage_name, elapsed_ms, summary_or_reply
        )
    } else {
        summary_or_reply
    };

    HarnessRouteResponse {
        r#type: resp_type.to_string(),
        active_stage: stage,
        stage_name: stage_name.to_string(),
        show_stage_telemetry: show_telemetry,
        latency_ms: elapsed_ms,
        summary: final_text.clone(),
        reply: final_text.clone(),
        response: final_text,
        artifacts,
        ab_choices,
        bundled_transaction,
        pain_memory_chip,
        can_undo,
        focused_app_id,
        // Quellen setzt nur der jeweilige Talent-Zweig nachträglich auf dem
        // zurückgegebenen Response (`resp.sources = …`). Leer heißt: rein lokal.
        sources: Vec::new(),
        transaction: None,
    }
}
