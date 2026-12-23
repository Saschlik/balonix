//! Stage-1 semantic route execution helpers (Zero Token Output).

use std::path::Path;
use std::process::Command;
use std::time::Instant;

use super::catalog_index::{
    is_safe_green_catalog_action, load_catalog_index_for_head, top_catalog_candidates_for_rerank,
};
use super::rerank::{
    call_rerank_server, decide_reranked_catalog_action, resolve_rerank_port, RerankMode,
    RERANK_MIN_MARGIN, RERANK_MIN_SIGMOID, RERANK_TOP_K,
};
use super::{
    decide_semantic_route_with_vector_os, match_vector_os_scores, query_has_numeric_param,
    SemanticDecision, SemanticRouteFlags, VECTOR_OS_SUBACTION_FLOOR, VECTOR_OS_TIE_MARGIN,
};
use crate::harness::layer3_perception::FocusedWindowContext;
use crate::harness::layer4_intent::vector_head::active_verified_head;
use crate::harness::layer4_intent::{IntentSignal, IntentSource, SemanticRouter};
use crate::harness::layer4_scheduler::dispatch::format_hardware_telemetry_report;
use crate::harness::layer4_scheduler::helpers::finalize_response;
use crate::harness::layer4_scheduler::types::{AbChoiceOption, HarnessRouteResponse};
use crate::harness::layer5_safety::ZeroCostUndoManager;
use crate::harness::layer6_talents::vector_os::{self, VectorOsDomain};
use crate::harness::layer6_talents::TalentRegistry;
use crate::harness::layer7_memory::MemoryStore;
use crate::harness::resolve_balonix_root;
use std::path::PathBuf;

pub(in crate::harness::layer4_scheduler) fn execute_catalog_action(
    home_dir: &str,
    action_id: &str,
    title_hint: Option<&str>,
) -> Result<String, String> {
    let index = load_catalog_index_for_head(home_dir, None).ok_or_else(|| {
        "Katalog-Index nicht verfügbar - Aktion wird nicht ausgeführt.".to_string()
    })?;
    if !is_safe_green_catalog_action(action_id, &index) {
        return Err(format!(
            "Katalog-Aktion »{}« ist nicht als grün + parameterlos freigegeben.",
            action_id
        ));
    }
    let root = resolve_balonix_root(home_dir);
    let backend = root.join("scripts/desktop_apps/settings_backend.py");
    if !Path::new(&backend).exists() {
        return Err("settings_backend.py nicht gefunden.".to_string());
    }
    let label = title_hint.unwrap_or(action_id);
    let kdl_candidates = [
        PathBuf::from(home_dir).join("balonix-personal/settings/input.kdl"),
        root.join("state/generated/input.kdl"),
        root.join("state/generated/layout.kdl"),
        root.join("state/generated/animations.kdl"),
        root.join("state/generated/window-rules.kdl"),
    ];
    let snapshot_paths: Vec<PathBuf> = kdl_candidates.into_iter().filter(|p| p.exists()).collect();
    if !snapshot_paths.is_empty() {
        let _ = ZeroCostUndoManager::new(home_dir).create_snapshot(
            &format!("Katalog-Aktion »{}« ({})", label, action_id),
            &snapshot_paths,
        );
    }
    let out = Command::new("python3")
        .arg(&backend)
        .arg("action")
        .arg(action_id)
        .output()
        .map_err(|e| format!("Ausführung fehlgeschlagen: {}", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Backend-Aktion fehlgeschlagen.".to_string()
        } else {
            err
        });
    }
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&stdout) {
        if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
            return Err(err.to_string());
        }
        if let Some(msg) = val.get("message").and_then(|v| v.as_str()) {
            return Ok(format!("✓ {}", msg));
        }
    }
    Ok(format!("✓ Ausgeführt: **{}** (`{}`)", label, action_id))
}

#[allow(clippy::too_many_arguments)]
fn execute_vector_os_decision(
    t0: Instant,
    query: &str,
    decision: SemanticDecision,
    stage_label: &str,
    focused: Option<&FocusedWindowContext>,
    show_telemetry: bool,
    has_undo: bool,
    focused_app_id: Option<String>,
    skip_ambiguity_stages: bool,
) -> Option<HarnessRouteResponse> {
    match decision {
        SemanticDecision::VectorOsAction { action_id, .. } => {
            let spec = vector_os::find_spec(&action_id)?;
            let msg = vector_os::execute_vector_os_action(spec, focused).ok()?;
            Some(finalize_response(
                t0,
                1,
                stage_label,
                show_telemetry,
                "agent_response",
                msg,
                Vec::new(),
                Vec::new(),
                None,
                None,
                has_undo,
                focused_app_id,
            ))
        }
        SemanticDecision::VectorOsAmbiguous {
            a_id,
            a_title,
            b_id,
            b_title,
        } if !skip_ambiguity_stages => {
            let ab_options = vec![
                AbChoiceOption {
                    slot: "A".to_string(),
                    talent_id: format!("vec_os:{}", a_id),
                    label: a_title,
                    execute_query: query.to_string(),
                },
                AbChoiceOption {
                    slot: "B".to_string(),
                    talent_id: format!("vec_os:{}", b_id),
                    label: b_title,
                    execute_query: query.to_string(),
                },
            ];
            Some(finalize_response(
                t0,
                1,
                "Stufe 1: A/B-Disambiguierung (Vektor-OS-Patt)",
                show_telemetry,
                "agent_response",
                format!(
                    "Zwei ähnliche OS-Aktionen für »{}« — meintest du [A] oder [B]? (Deine Wahl wird dauerhaft gelernt)",
                    query
                ),
                Vec::new(),
                ab_options,
                None,
                None,
                has_undo,
                focused_app_id,
            ))
        }
        _ => None,
    }
}

/// Attempts Balo-first Stage-1 resolution (Zero Token Output) before falling back to `gemma-4-e2b`.
#[allow(clippy::too_many_arguments)]
pub(in crate::harness::layer4_scheduler) fn try_execute_semantic_stage1(
    t0: Instant,
    home_dir: &str,
    query: &str,
    signal: Option<&IntentSignal>,
    focused: Option<&FocusedWindowContext>,
    show_telemetry: bool,
    has_undo: bool,
    focused_app_id: Option<String>,
    flags: SemanticRouteFlags,
) -> Option<HarnessRouteResponse> {
    let active_head = signal
        .filter(|s| s.source == IntentSource::VectorHead)
        .and_then(|_| active_verified_head());
    let catalog = signal
        .filter(|s| s.is_semantic() && s.query_vec.is_some())
        .and_then(|_| load_catalog_index_for_head(home_dir, active_head.as_deref()));

    let vector_os_scores: Vec<(&'static str, f32)> = signal
        .filter(|s| s.is_semantic())
        .and_then(|s| s.query_vec.as_deref())
        .map(|q_vec| {
            let anchors = vector_os::anchors_all();
            SemanticRouter::score_cached_anchors(home_dir, q_vec, &anchors)
        })
        .unwrap_or_default();

    let vec_slice = (!vector_os_scores.is_empty()).then_some(vector_os_scores.as_slice());
    let decision =
        decide_semantic_route_with_vector_os(query, signal, catalog.as_deref(), vec_slice, flags);

    match decision {
        SemanticDecision::ChitchatReply(reply) => Some(finalize_response(
            t0,
            1,
            "Stufe 1: Balo Direkt-Antwort (0 LLM-Tokens)",
            show_telemetry,
            "agent_response",
            reply,
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            focused_app_id,
        )),
        SemanticDecision::TalentAmbiguous {
            a_id,
            a_title,
            b_id,
            b_title,
        } => {
            let ab_options = vec![
                AbChoiceOption {
                    slot: "A".to_string(),
                    talent_id: a_id,
                    label: a_title,
                    execute_query: query.to_string(),
                },
                AbChoiceOption {
                    slot: "B".to_string(),
                    talent_id: b_id,
                    label: b_title,
                    execute_query: query.to_string(),
                },
            ];
            Some(finalize_response(
                t0,
                1,
                "Stufe 1: A/B-Disambiguierung (Vektor-Patt)",
                show_telemetry,
                "agent_response",
                format!(
                    "Mehrdeutige Absicht für »{}« erkannt — meintest du [A] oder [B]? (Deine Wahl wird dauerhaft gelernt)",
                    query
                ),
                Vec::new(),
                ab_options,
                None,
                None,
                has_undo,
                focused_app_id,
            ))
        }
        SemanticDecision::CatalogAmbiguous {
            a_id,
            a_title,
            b_id,
            b_title,
        } => {
            let ab_options = vec![
                AbChoiceOption {
                    slot: "A".to_string(),
                    talent_id: format!("catalog:{}", a_id),
                    label: a_title,
                    execute_query: query.to_string(),
                },
                AbChoiceOption {
                    slot: "B".to_string(),
                    talent_id: format!("catalog:{}", b_id),
                    label: b_title,
                    execute_query: query.to_string(),
                },
            ];
            Some(finalize_response(
                t0,
                1,
                "Stufe 1: A/B-Disambiguierung (Katalog-Patt)",
                show_telemetry,
                "agent_response",
                format!(
                    "Zwei ähnliche System-Aktionen für »{}« — meintest du [A] oder [B]? (Deine Wahl wird dauerhaft gelernt)",
                    query
                ),
                Vec::new(),
                ab_options,
                None,
                None,
                has_undo,
                focused_app_id,
            ))
        }
        d @ (SemanticDecision::VectorOsAction { .. }
        | SemanticDecision::VectorOsAmbiguous { .. }) => execute_vector_os_decision(
            t0,
            query,
            d,
            "Stufe 1: Balo Vektor-OS-Tool (0 LLM-Tokens)",
            focused,
            show_telemetry,
            has_undo,
            focused_app_id,
            flags.skip_ambiguity_stages,
        ),
        SemanticDecision::CatalogAction { action_id, title } => {
            let msg = execute_catalog_action(home_dir, &action_id, Some(&title)).ok()?;
            Some(finalize_response(
                t0,
                1,
                "Stufe 1: Balo Katalog-Vektor (0 LLM-Tokens)",
                show_telemetry,
                "agent_response",
                msg,
                Vec::new(),
                Vec::new(),
                None,
                None,
                has_undo,
                focused_app_id,
            ))
        }
        SemanticDecision::TalentDirect { talent_id } => match talent_id.as_str() {
            "hardware_telemetry" => {
                let q_vec = signal.and_then(|s| s.query_vec.as_deref())?;
                let aspect = SemanticRouter::classify_hardware_aspect(home_dir, q_vec)?;
                let msg = format_hardware_telemetry_report(home_dir, aspect);
                Some(finalize_response(
                    t0,
                    1,
                    "Stufe 1: Balo Vektor-Routing -> Hardware-Telemetrie",
                    show_telemetry,
                    "agent_response",
                    msg,
                    Vec::new(),
                    Vec::new(),
                    None,
                    None,
                    has_undo,
                    focused_app_id,
                ))
            }
            "hardware_doctor" => {
                let msg = TalentRegistry::execute_doctor(query).ok()?;
                Some(finalize_response(
                    t0,
                    1,
                    "Stufe 1: Balo Vektor-Routing -> Hardware Doctor",
                    show_telemetry,
                    "agent_response",
                    msg,
                    Vec::new(),
                    Vec::new(),
                    None,
                    None,
                    has_undo,
                    focused_app_id,
                ))
            }
            "project_graph" => {
                let msg = TalentRegistry::execute_project_graph(home_dir, query).ok()?;
                Some(finalize_response(
                    t0,
                    1,
                    "Stufe 1: Balo Vektor-Routing -> Projekt-Graph",
                    show_telemetry,
                    "agent_response",
                    msg,
                    Vec::new(),
                    Vec::new(),
                    None,
                    None,
                    has_undo,
                    focused_app_id,
                ))
            }
            "studio_media" => {
                if let Ok(msg) = TalentRegistry::execute_studio_media(home_dir, query) {
                    return Some(finalize_response(
                        t0,
                        1,
                        "Stufe 1: Balo Vektor-Routing -> Studio & Ästhetik",
                        show_telemetry,
                        "agent_response",
                        msg,
                        Vec::new(),
                        Vec::new(),
                        None,
                        None,
                        has_undo,
                        focused_app_id,
                    ));
                }
                let audio_scores: Vec<(&str, f32)> = vector_os_scores
                    .iter()
                    .copied()
                    .filter(|&(id, _)| {
                        vector_os::find_spec(id).is_some_and(|s| {
                            matches!(
                                s.domain,
                                VectorOsDomain::PipeWireAudio | VectorOsDomain::MediaMpris
                            )
                        })
                    })
                    .collect();
                let sub = match_vector_os_scores(
                    &audio_scores,
                    true,
                    true,
                    query_has_numeric_param(query),
                    VECTOR_OS_SUBACTION_FLOOR,
                    VECTOR_OS_TIE_MARGIN,
                )?;
                execute_vector_os_decision(
                    t0,
                    query,
                    sub,
                    "Stufe 1: Balo Vektor-OS-Tool -> PipeWire & Medien (0 LLM-Tokens)",
                    focused,
                    show_telemetry,
                    has_undo,
                    focused_app_id,
                    flags.skip_ambiguity_stages,
                )
            }
            "spatial_niri" => {
                if let Ok(msg) = TalentRegistry::execute_spatial_niri(query, focused) {
                    return Some(finalize_response(
                        t0,
                        1,
                        "Stufe 1: Balo Vektor-Routing -> Niri Raumsteuerung",
                        show_telemetry,
                        "agent_response",
                        msg,
                        Vec::new(),
                        Vec::new(),
                        None,
                        None,
                        has_undo,
                        focused_app_id,
                    ));
                }
                let niri_scores: Vec<(&str, f32)> = vector_os_scores
                    .iter()
                    .copied()
                    .filter(|&(id, _)| {
                        vector_os::find_spec(id)
                            .is_some_and(|s| s.domain == VectorOsDomain::NiriWayland)
                    })
                    .collect();
                let sub = match_vector_os_scores(
                    &niri_scores,
                    true,
                    true,
                    query_has_numeric_param(query),
                    VECTOR_OS_SUBACTION_FLOOR,
                    VECTOR_OS_TIE_MARGIN,
                )?;
                execute_vector_os_decision(
                    t0,
                    query,
                    sub,
                    "Stufe 1: Balo Vektor-OS-Tool -> Niri / Wayland (0 LLM-Tokens)",
                    focused,
                    show_telemetry,
                    has_undo,
                    focused_app_id,
                    flags.skip_ambiguity_stages,
                )
            }
            "flow_protection" => {
                let msg = TalentRegistry::execute_flow_protection(home_dir, query).ok()?;
                Some(finalize_response(
                    t0,
                    1,
                    "Stufe 1: Balo Vektor-Routing -> Flow-Protection",
                    show_telemetry,
                    "agent_response",
                    msg,
                    Vec::new(),
                    Vec::new(),
                    None,
                    None,
                    has_undo,
                    focused_app_id,
                ))
            }
            "perceptual_search" => {
                let hits = TalentRegistry::execute_perceptual_search(home_dir, query, 12);
                if hits.is_empty() {
                    return None;
                }
                if let Some(top) = hits.first() {
                    if let Some(p) = top.get("path").and_then(|v| v.as_str()) {
                        MemoryStore::new(home_dir).record_recent_activity(Some(p), None);
                    }
                }
                let msg = format!(
                    "{} passende Dateien/Medien für »{}« gefunden.",
                    hits.len(),
                    query
                );
                Some(finalize_response(
                    t0,
                    1,
                    "Stufe 1: Balo Vektor-Routing -> Perzeptuelle Mediensuche",
                    show_telemetry,
                    "agent_response",
                    msg,
                    hits,
                    Vec::new(),
                    None,
                    None,
                    has_undo,
                    focused_app_id,
                ))
            }
            _ => None,
        },
        SemanticDecision::None => {
            let mode = RerankMode::from_env();
            if mode == RerankMode::Off
                || flags.is_readonly_mode
                || flags.is_question_or_chat
                || flags.has_negation
                || flags.has_attachment
                || flags.is_multi_talent
                || flags.is_scheduled_request
                || query_has_numeric_param(query)
            {
                return None;
            }
            let (Some(q_vec), Some(cat)) = (
                signal.and_then(|s| s.query_vec.as_deref()),
                catalog.as_deref(),
            ) else {
                return None;
            };
            let cands = top_catalog_candidates_for_rerank(q_vec, cat, RERANK_TOP_K);
            let scores = call_rerank_server(resolve_rerank_port(), query, &cands)?;
            let reranked = decide_reranked_catalog_action(
                &scores,
                cat,
                RERANK_MIN_SIGMOID,
                RERANK_MIN_MARGIN,
            )?;
            if mode == RerankMode::Shadow {
                if let Some(top) = scores.first() {
                    eprintln!(
                        "[rerank:shadow] top={} sig={:.3} logit={:.3} decision={:?}",
                        top.id, top.sigmoid, top.logit, reranked
                    );
                }
                return None;
            }
            match reranked {
                SemanticDecision::CatalogAction { action_id, title } => {
                    let msg = execute_catalog_action(home_dir, &action_id, Some(&title)).ok()?;
                    Some(finalize_response(
                        t0,
                        2,
                        "Stufe 2: Balo Reranker (mmarco-Q8_0, 0 LLM-Tokens)",
                        show_telemetry,
                        "agent_response",
                        msg,
                        Vec::new(),
                        Vec::new(),
                        None,
                        None,
                        has_undo,
                        focused_app_id,
                    ))
                }
                SemanticDecision::CatalogAmbiguous {
                    a_id,
                    a_title,
                    b_id,
                    b_title,
                } if !flags.skip_ambiguity_stages => {
                    let ab_options = vec![
                        AbChoiceOption {
                            slot: "A".to_string(),
                            talent_id: format!("catalog:{}", a_id),
                            label: a_title,
                            execute_query: query.to_string(),
                        },
                        AbChoiceOption {
                            slot: "B".to_string(),
                            talent_id: format!("catalog:{}", b_id),
                            label: b_title,
                            execute_query: query.to_string(),
                        },
                    ];
                    Some(finalize_response(
                        t0,
                        2,
                        "Stufe 2: A/B-Disambiguierung (Reranker-Patt)",
                        show_telemetry,
                        "agent_response",
                        format!(
                            "Zwei ähnliche Aktionen für »{}« — meintest du [A] oder [B]?",
                            query
                        ),
                        Vec::new(),
                        ab_options,
                        None,
                        None,
                        has_undo,
                        focused_app_id,
                    ))
                }
                _ => None,
            }
        }
    }
}
