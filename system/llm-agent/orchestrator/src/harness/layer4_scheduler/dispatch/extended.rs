//! Extended talent & multi-action dispatch helpers for Layer 4.

use super::super::helpers::finalize_response;
use super::super::types::HarnessRouteResponse;
use super::{dispatch_llm_tool_call, format_hardware_telemetry_report};
use crate::harness::layer3_perception::FocusedWindowContext;
use crate::harness::layer6_talents::TalentRegistry;
use std::time::Instant;

#[allow(clippy::too_many_arguments)]
pub fn dispatch_multi_action(
    t0: Instant,
    home_dir: &str,
    query: &str,
    actions: &[(String, String)],
    focused: Option<&FocusedWindowContext>,
    show_telemetry: bool,
    has_undo: bool,
    focused_app_id: Option<String>,
) -> HarnessRouteResponse {
    let mut executed: Vec<String> = Vec::new();
    let mut failed_at: Option<usize> = None;

    for (index, (action_cmd, explanation)) in actions.iter().enumerate() {
        let resp = dispatch_llm_tool_call(
            t0,
            home_dir,
            query,
            action_cmd,
            explanation,
            focused,
            show_telemetry,
            has_undo,
            focused_app_id.clone(),
            Vec::new(),
            true,
        );

        // A bundled declarative transaction needs user confirmation -> stop here.
        if resp.bundled_transaction.is_some() {
            return resp;
        }

        let succeeded = !resp.reply.starts_with("ℹ️")
            && !resp.reply.starts_with("⚠️")
            && !resp.reply.starts_with("🛡️")
            && !resp.reply.starts_with("🚨")
            && !resp.reply.trim().is_empty();
        executed.push(resp.reply);
        if !succeeded {
            failed_at = Some(index);
            break;
        }
    }

    let mut summary = executed.join("\n\n");
    if let Some(index) = failed_at {
        summary.push_str(&format!(
            "\n\n⚠️ Plan nach Schritt {}/{} gestoppt — die restlichen Aktionen wurden nicht ausgeführt.",
            index + 1,
            actions.len()
        ));
    }
    if let Some((_, explanation)) = actions.last() {
        if !explanation.is_empty() {
            summary.push_str(&format!("\n\n{}", explanation));
        }
    }

    finalize_response(
        t0,
        3,
        "Stufe 3: LLM Multi-Tool-Plan (sequenziell)",
        show_telemetry,
        "agent_response",
        summary,
        Vec::new(),
        Vec::new(),
        None,
        None,
        has_undo,
        focused_app_id,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn execute_by_talent_id(
    t0: Instant,
    home_dir: &str,
    talent_id: &str,
    query: &str,
    focused: Option<&FocusedWindowContext>,
    show_telemetry: bool,
    has_undo: bool,
    focused_app_id: Option<String>,
) -> HarnessRouteResponse {
    match talent_id {
        "studio_media" => {
            if let Ok(msg) = TalentRegistry::execute_studio_media(home_dir, query) {
                return finalize_response(
                    t0,
                    1,
                    "Stufe 1: Gelernte A/B-Präferenz -> Studio & Ästhetik",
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
        "declarative_os" => {
            let q = if query.to_lowercase().contains("install") {
                query.to_string()
            } else {
                format!("installiere {}", query)
            };
            if let Ok(bundle) =
                TalentRegistry::prepare_bundled_declarative_transaction(home_dir, &q, focused)
            {
                return finalize_response(
                    t0,
                    1,
                    "Stufe 1: Gelernte A/B-Präferenz -> Deklarativ",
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
        }
        "spatial_niri" => {
            if let Ok(msg) = TalentRegistry::execute_spatial_niri(query, focused) {
                return finalize_response(
                    t0,
                    1,
                    "Stufe 1: Gelernte A/B-Präferenz -> Niri",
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
        "flow_protection" => {
            if let Ok(msg) = TalentRegistry::execute_flow_protection(home_dir, query) {
                return finalize_response(
                    t0,
                    1,
                    "Stufe 1: Gelernte A/B-Präferenz -> Flow-Protection",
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
        "project_graph" => {
            if let Ok(msg) = TalentRegistry::execute_project_graph(home_dir, query) {
                return finalize_response(
                    t0,
                    1,
                    "Stufe 1: Gelernte A/B-Präferenz -> Projekt-Graph",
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
        "hardware_doctor" => {
            if let Ok(msg) = TalentRegistry::execute_doctor(query) {
                return finalize_response(
                    t0,
                    1,
                    "Stufe 1: Gelernte A/B-Präferenz -> Balo Silent Hardware Doctor",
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
        "hardware_telemetry" => {
            let signal = crate::harness::layer4_intent::SemanticRouter::classify(home_dir, query);
            let aspect = signal
                .query_vec
                .as_deref()
                .and_then(|v| {
                    crate::harness::layer4_intent::SemanticRouter::classify_hardware_aspect(
                        home_dir, v,
                    )
                })
                .unwrap_or("display");
            let msg = format_hardware_telemetry_report(home_dir, aspect);
            return finalize_response(
                t0,
                1,
                "Stufe 1: Gelernte A/B-Präferenz -> Hardware-Telemetrie",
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
        "perceptual_search" => {
            let hits = TalentRegistry::execute_perceptual_search(home_dir, query, 12);
            if !hits.is_empty() {
                let msg = format!(
                    "{} passende Dateien/Medien für »{}« gefunden.",
                    hits.len(),
                    query
                );
                return finalize_response(
                    t0,
                    1,
                    "Stufe 1: Gelernte A/B-Präferenz -> Perzeptuelle Mediensuche",
                    show_telemetry,
                    "agent_response",
                    msg,
                    hits,
                    Vec::new(),
                    None,
                    None,
                    has_undo,
                    focused_app_id,
                );
            }
        }
        id if id.starts_with("catalog:") => {
            let action_id = id.trim_start_matches("catalog:");
            if let Ok(msg) =
                super::super::route_semantic::execute_catalog_action(home_dir, action_id, None)
            {
                return finalize_response(
                    t0,
                    1,
                    "Stufe 1: Gelernte A/B-Präferenz -> Balo Katalog-Aktion",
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
        id if id.starts_with("vec_os:") => {
            let action_id = id.trim_start_matches("vec_os:");
            if let Some(spec) = crate::harness::layer6_talents::vector_os::find_spec(action_id) {
                if let Ok(msg) = crate::harness::layer6_talents::vector_os::execute_vector_os_action(
                    spec, focused,
                ) {
                    return finalize_response(
                        t0,
                        1,
                        "Stufe 1: Gelernte A/B-Präferenz -> Balo Vektor-OS-Tool",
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
        }
        _ => {}
    }
    // Fall back into the cascade without re-matching the learned A/B preference,
    // otherwise a talent that cannot handle the phrase would recurse infinitely.
    super::super::route::route_and_execute_inner(home_dir, query, false, true)
}

pub(super) fn try_dispatch_extended_talent(
    home_dir: &str,
    raw_query: &str,
    cmd_trimmed: &str,
    focused: Option<&FocusedWindowContext>,
) -> Option<(&'static str, Result<String, String>)> {
    use crate::harness::layer6_talents::{
        btrfs_timetravel::{execute_btrfs_timetravel_intent, BtrfsTimeTravelIntent},
        calendar_web::{execute_calendar_web_intent, CalendarWebIntent},
        clipboard_vault::{execute_clipboard_vault_intent, ClipboardVaultIntent},
        clock_app::{execute_clock_app_intent, ClockAppIntent},
        connectivity::{execute_connectivity_intent, ConnectivityIntent},
        creative_bridges::{execute_creative_bridge_intent, CreativeBridgeIntent},
        design_inspector::{execute_design_inspector_intent, DesignInspectorIntent},
        documents::{execute_document_intent, DocumentIntent},
        media_tools::{execute_media_tools_intent, MediaToolsIntent},
        pdf_studio::{execute_pdf_studio_intent, PdfStudioIntent},
        scenes::{execute_scene_intent, SceneIntent},
        storage_detective::{execute_storage_detective_intent, StorageDetectiveIntent},
        system_inspect::{execute_system_inspect_intent, SystemInspectIntent},
        time_tracker::{execute_time_tracker_intent, TimeTrackerIntent},
        unit_calc::{execute_unit_calc_intent, UnitCalcIntent},
        vision::{execute_vision_intent, VisionIntent},
    };

    if let Some(spec) =
        crate::harness::layer6_talents::vector_os::parse_vector_os_tool_call(cmd_trimmed)
    {
        return Some((
            "Vektor-OS-Tool (Wayland / PipeWire / MPRIS)",
            crate::harness::layer6_talents::vector_os::execute_vector_os_action(spec, focused),
        ));
    }

    if let Some(pdf_res) = PdfStudioIntent::parse_tool(cmd_trimmed) {
        return Some((
            "PDF-Werkstatt & OCR",
            pdf_res.and_then(|intent| execute_pdf_studio_intent(home_dir, &intent)),
        ));
    }
    if let Some(design_res) = DesignInspectorIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Design-Inspektor",
            design_res.and_then(|intent| execute_design_inspector_intent(home_dir, &intent)),
        ));
    }
    if let Some(storage_res) = StorageDetectiveIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Speicher-Detektiv & Archive",
            storage_res.and_then(|intent| execute_storage_detective_intent(home_dir, &intent)),
        ));
    }
    if let Some(calc_res) = UnitCalcIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Medien- & Einheiten-Rechner",
            calc_res.and_then(|intent| execute_unit_calc_intent(&intent)),
        ));
    }
    if let Some(timer_res) = TimeTrackerIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Projekt-Zeiterfassung",
            timer_res.and_then(|intent| execute_time_tracker_intent(home_dir, &intent)),
        ));
    }
    if let Some(clock_res) = ClockAppIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Balonix Uhr",
            clock_res.and_then(|intent| execute_clock_app_intent(home_dir, &intent)),
        ));
    }
    if let Some(vault_res) = ClipboardVaultIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Clipboard-Vault & Snippets",
            vault_res.and_then(|intent| execute_clipboard_vault_intent(home_dir, &intent, focused)),
        ));
    }
    if let Some(tt_res) = BtrfsTimeTravelIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Btrfs-Zeitreise",
            tt_res.and_then(|intent| execute_btrfs_timetravel_intent(home_dir, &intent)),
        ));
    }
    if let Some(bridge_res) = CreativeBridgeIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Kreativ-App-Brücke",
            bridge_res.and_then(|intent| execute_creative_bridge_intent(home_dir, &intent)),
        ));
    }
    if let Some(plumber_res) = crate::plan9::plumber::daemon::PlumberIntent::parse_tool(cmd_trimmed)
    {
        return Some((
            "Balo-Plumber (Universal-Router)",
            plumber_res.and_then(|intent| {
                crate::plan9::plumber::daemon::execute_plumber_intent(home_dir, &intent)
            }),
        ));
    }
    if let Some(factotum_res) =
        crate::plan9::factotum::daemon::FactotumIntent::parse_tool(cmd_trimmed)
    {
        return Some((
            "Balo-Factotum (Key-Broker)",
            factotum_res.and_then(|intent| {
                crate::plan9::factotum::daemon::execute_factotum_intent(home_dir, &intent)
            }),
        ));
    }
    if let Some(venti_res) = crate::plan9::venti::daemon::VentiIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Balo-Venti (Zeitreise-Speicher)",
            venti_res.and_then(|intent| {
                crate::plan9::venti::daemon::execute_venti_intent(home_dir, &intent)
            }),
        ));
    }

    if let Some(intent) = VisionIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Multimodales Sehen",
            execute_vision_intent(home_dir, &intent, focused),
        ));
    }

    if let Some(scene_res) = SceneIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Arbeits-Szenen & Modi",
            scene_res.and_then(|intent| execute_scene_intent(home_dir, &intent)),
        ));
    }

    if let Some(intent) = SystemInspectIntent::parse_tool(cmd_trimmed) {
        return Some((
            "System-Inspektion & Display",
            execute_system_inspect_intent(home_dir, &intent),
        ));
    }
    if let Some(intent) = MediaToolsIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Kreative Medienwerkzeuge",
            execute_media_tools_intent(home_dir, &intent),
        ));
    }
    if let Some(intent) = ConnectivityIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Geräte, Netzwerk & Energie",
            execute_connectivity_intent(home_dir, &intent),
        ));
    }
    if let Some(intent) = DocumentIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Dokumente & Zwischenablage",
            execute_document_intent(home_dir, &intent, focused, raw_query),
        ));
    }
    if let Some(intent) = CalendarWebIntent::parse_tool(cmd_trimmed) {
        return Some((
            "Kalender, Notizen & Web",
            execute_calendar_web_intent(home_dir, &intent, raw_query),
        ));
    }
    let cmd_low = cmd_trimmed.to_lowercase();
    if cmd_low == "calendar"
        || cmd_low.starts_with("calendar ")
        || cmd_low == "note"
        || cmd_low.starts_with("note ")
        || cmd_low == "web"
        || cmd_low.starts_with("web ")
    {
        return Some((
            "Kalender, Notizen & Web",
            Err("Bitte gib einen gültigen Titel bzw. eine URL für Kalender, Notizen oder Web-Abruf an.".to_string()),
        ));
    }
    None
}
