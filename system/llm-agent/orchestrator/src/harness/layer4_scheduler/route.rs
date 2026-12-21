//! Layer 4 Scheduler: 4-Stage Routing Cascade & Reflex Core

use super::dispatch::execute_by_talent_id;
use super::helpers::{
    finalize_response, is_multi_clause_compound, is_multi_talent_compound,
    parse_arrange_window_apps,
};
use super::route_llm::{execute_stage3_llm, Stage3Context};
use super::route_stage0::try_stage0_reflexes;
use super::types::{ConceptPlanner, GrammarDagPlanner, HarnessRouteResponse, TransactionCardInfo};
use crate::harness::feedback_memory::FeedbackMemoryStore;
use crate::harness::layer3_perception::PerceptionEngine;
use crate::harness::layer5_safety::{CognitiveMode, SafetyCage, ZeroCostUndoManager};
use crate::harness::layer6_talents::{schedule, spatial, studio, TalentRegistry};
use crate::harness::layer7_memory::MemoryStore;
use std::time::Instant;

mod live_typing;
mod resume_intent;
use live_typing::live_typing_response;
use resume_intent::resume_intent_payload;

pub fn route_and_execute(
    home_dir: &str,
    raw_query: &str,
    live_typing_only: bool,
) -> HarnessRouteResponse {
    let undo_mgr = ZeroCostUndoManager::new(home_dir);
    let top_tx_before = if live_typing_only {
        None
    } else {
        undo_mgr.load_history().last().map(|t| t.tx_id.clone())
    };
    let mut resp = route_and_execute_inner(home_dir, raw_query, live_typing_only, false);
    if !live_typing_only && resp.transaction.is_none() {
        if let Some(last_tx) = undo_mgr.load_history().into_iter().last() {
            if Some(&last_tx.tx_id) != top_tx_before.as_ref() && !last_tx.files.is_empty() {
                resp.can_undo = true;
                resp.transaction = Some(TransactionCardInfo::from_executed(&last_tx));
                FeedbackMemoryStore::new(home_dir).record_last_action(
                    raw_query,
                    &last_tx.summary,
                    Some("transaction"),
                    None,
                );
            }
        }
    }
    resp
}

/// `skip_ambiguity_stages` prevents the learned A/B preference and the A/B
/// disambiguation from re-routing the same query when a talent reflex falls back
/// into the cascade (would otherwise recurse forever).
pub(super) fn route_and_execute_inner(
    home_dir: &str,
    raw_query: &str,
    live_typing_only: bool,
    skip_ambiguity_stages: bool,
) -> HarnessRouteResponse {
    let t0 = Instant::now();
    let store = MemoryStore::new(home_dir);
    let cfg = store.load_config();
    let query = raw_query.trim();

    // Fast-path für Live-Typing in der Omni-Bar → route/live_typing.rs
    if live_typing_only && !query.is_empty() {
        return live_typing_response(home_dir, query, t0, cfg.show_routing_telemetry);
    }

    let privacy_apps = store.load_privacy_apps();
    let blocked_ids: Vec<String> = privacy_apps
        .iter()
        .filter(|a| a.blocked)
        .map(|a| a.app_id.clone())
        .collect();

    let focused = PerceptionEngine::probe_focused_window(&blocked_ids);
    let focused_app_id = focused.as_ref().map(|f| f.app_id.clone());
    let undo_mgr = ZeroCostUndoManager::new(home_dir);
    let has_undo = !undo_mgr.load_history().is_empty();

    // Empty query when opening the Pill:
    // 1. Check Smart Pill-Open (Finish-to-Standby completed job cache)
    // 2. Check proactive Pain-Memory crash ringbuffer (0% LLM!)
    if query.is_empty() {
        if let Some(done_job) = store.pop_undelivered_finished_job() {
            return finalize_response(
                t0,
                0,
                "Finish-to-Standby Ergebnis",
                cfg.show_routing_telemetry,
                "agent_response",
                format!(
                    "✓ Fertiggestellt im Hintergrund (»{}«):\n{}",
                    done_job.prompt, done_job.response_summary
                ),
                Vec::new(),
                Vec::new(),
                None,
                None,
                has_undo,
                focused_app_id,
            );
        }
        let crashes = PerceptionEngine::probe_pain_memory();
        let crash_chip = crashes.first().map(|c| c.actionable_prompt.clone());
        return finalize_response(
            t0,
            0,
            "Standby-Bereitschaft",
            cfg.show_routing_telemetry,
            "agent_response",
            String::new(),
            Vec::new(),
            Vec::new(),
            None,
            crash_chip,
            has_undo,
            focused_app_id,
        );
    }

    let q_lower = query.to_lowercase();

    crate::harness::stage::report(home_dir, 0, "SECURITY CHECK RUNNING…");

    // ══════════════════════════════════════════════════════════════════
    // STAGE 0: Deterministic Rust Reflex & Immune Firewall (< 0.2 ms)
    // ══════════════════════════════════════════════════════════════════
    let firewall_verdict = SafetyCage::evaluate_prompt_injection_firewall(query, None);
    if !live_typing_only && firewall_verdict.blocked {
        let msg = firewall_verdict.security_explanation_de.unwrap_or_else(|| {
                "🛡️ Balonix Immune Firewall (M2.3): Anfrage durch Read-Only Cognitive Mode blockiert.".to_string()
            });
        return finalize_response(
            t0,
            0,
            "Stufe 0: Indirect Prompt Injection Firewall (balo-immune)",
            cfg.show_routing_telemetry,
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

    crate::harness::stage::report(home_dir, 1, "ANALYZING INTENT & CONTEXT…");

    if !live_typing_only {
        if let Some(resp) = try_stage0_reflexes(
            t0,
            home_dir,
            &q_lower,
            cfg.show_routing_telemetry,
            has_undo,
            focused_app_id.as_deref(),
        ) {
            return resp;
        }
    }

    let is_multi_talent = is_multi_talent_compound(&q_lower) || is_multi_clause_compound(&q_lower);
    // Learned A/B preferences only apply to single-intent phrases (never swallow compounds).
    if !skip_ambiguity_stages && !live_typing_only && !is_multi_talent {
        if let Some(learned) = store.load_ab_preferences().into_iter().find(|p| {
            p.raw_phrase.eq_ignore_ascii_case(query)
                && p.chosen_talent_id != "deep_llm"
                && !FeedbackMemoryStore::new(home_dir).has_active_exact_contradiction(query)
        }) {
            return execute_by_talent_id(
                t0,
                home_dir,
                &learned.chosen_talent_id,
                query,
                focused.as_ref(),
                cfg.show_routing_telemetry,
                has_undo,
                focused_app_id,
            );
        }
    }

    // ══════════════════════════════════════════════════════════════════
    // STAGE 1: Fast Semantic Vector & Modality Match (~8 ms)
    // ══════════════════════════════════════════════════════════════════
    // Wikipedia Knowledge Talent (`wiki <suchbegriff>` or `wikipedia <suchbegriff>`)
    let is_wiki_query =
        !live_typing_only && (q_lower.starts_with("wiki ") || q_lower.starts_with("wikipedia "));
    if is_wiki_query {
        let term = if let Some(t) = query.strip_prefix("wikipedia ") {
            t.trim()
        } else if let Some(t) = query.strip_prefix("wiki ") {
            t.trim()
        } else if let Some(t) = query.strip_prefix("Wikipedia ") {
            t.trim()
        } else if let Some(t) = query.strip_prefix("Wiki ") {
            t.trim()
        } else {
            query
        };
        if !term.is_empty() {
            let (msg, sources) = match TalentRegistry::execute_wikipedia_knowledge(home_dir, term) {
                Ok(answer) => (answer.text, answer.source.into_iter().collect()),
                Err(e) => (e, Vec::new()),
            };
            let mut resp = finalize_response(
                t0,
                1,
                "Stufe 1: Wikipedia Wissens-Talent",
                cfg.show_routing_telemetry,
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
            resp.sources = sources;
            return resp;
        }
    }

    // Episodic Continuity & Resume Intent (Stage 1 Reflex) → route/resume_intent.rs
    if !live_typing_only {
        if let Some((msg, artifacts)) = resume_intent_payload(&q_lower, &store) {
            return finalize_response(
                t0,
                1,
                "Stufe 1: Episodischer Arbeitskontext",
                cfg.show_routing_telemetry,
                "agent_response",
                msg,
                artifacts,
                Vec::new(),
                None,
                None,
                has_undo,
                focused_app_id,
            );
        }
    }

    let is_search_where_question = q_lower.contains("wo ist")
        || q_lower.contains("wo sind")
        || q_lower.contains("wo liegt")
        || q_lower.contains("wo liegen")
        || q_lower.contains("finde")
        || q_lower.contains("suche")
        || q_lower.contains("where is")
        || q_lower.contains("where are")
        || q_lower.contains("where did i")
        || q_lower.contains("search")
        || q_lower.contains("find ")
        || q_lower.contains("locate ")
        || q_lower.contains("show me");

    let mut is_question_or_chat = (!is_search_where_question && q_lower.ends_with('?'))
        || q_lower.starts_with("warum ")
        || q_lower.starts_with("wieso ")
        || q_lower.starts_with("weshalb ")
        || q_lower.starts_with("wie ")
        || q_lower.starts_with("erkläre ")
        || q_lower.starts_with("analysiere ")
        || q_lower.starts_with("was ist ")
        || q_lower.starts_with("sag mir ")
        || q_lower.starts_with("wer bist ")
        || q_lower.starts_with("why ")
        || q_lower.starts_with("how ")
        || q_lower.starts_with("what is ")
        || q_lower.starts_with("what are ")
        || q_lower.starts_with("who is ")
        || q_lower.starts_with("who are ")
        || q_lower.starts_with("explain ")
        || q_lower.starts_with("tell me ");

    let is_lexical_question =
        is_question_or_chat || crate::harness::layer4_intent::looks_like_question(&q_lower);
    let has_negation = crate::harness::layer4_intent::contains_negation_polarity(query);
    let has_attachment = super::route_semantic::query_has_media_attachment(query);
    let is_readonly_mode = firewall_verdict.cognitive_mode == CognitiveMode::ReadOnlyCognitive;
    let is_scheduled_request =
        !is_question_or_chat && schedule::has_temporal_schedule_cue(&q_lower);

    // Fast-Path 1: Deterministic lexical chitchat (< 0.5 ms, 0 HTTP calls).
    if !live_typing_only
        && !has_negation
        && !has_attachment
        && crate::harness::layer4_intent::is_chitchat(&q_lower)
    {
        return finalize_response(
            t0,
            1,
            "Stufe 1: Balo Direkt-Antwort (0 LLM-Tokens)",
            cfg.show_routing_telemetry,
            "agent_response",
            crate::harness::layer4_intent::chitchat_reply(query),
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            focused_app_id,
        );
    }

    let is_declarative_intent = !is_question_or_chat
        && (q_lower.starts_with("installiere ")
            || q_lower.starts_with("install ")
            || q_lower.starts_with("deinstalliere ")
            || q_lower.starts_with("entferne paket ")
            || q_lower.contains("fensterregel")
            || q_lower.contains("window-rule"));

    // Die Geschwister-Talente für den Reflex, eine Stelle pro Frage (R-01).
    let is_studio_reflex = studio::is_studio_reflex(&q_lower, is_lexical_question);
    // Musik-, Player- und App-Befehle (»spotify«, »pause«, »kill …«) lösen hier bewusst KEINEN
    // Reflex mehr aus: Sie gehen an Gemma, die den Satz versteht und das passende Tool wählt.

    let is_spatial_niri = spatial::is_spatial_reflex(&q_lower, is_lexical_question);

    // Perceptual Search (EmbeddingGemma 2 / SQLite index):
    // Only run early if the query is an explicit file search or a single non-reflex token,
    // avoiding 65 ms search overhead on Niri window commands, Studio/Theme reflexes, or declarative packages!
    let word_count = query.split_whitespace().count();
    let is_explicit_search_words = {
        let q = q_lower.trim();
        q.starts_with("ich suche")
            || q.starts_with("ich finde")
            || q.starts_with("suche ")
            || q.starts_with("finde ")
            || q.starts_with("zeig ")
            || q.starts_with("zeige ")
            || q.starts_with("search ")
            || q.starts_with("find ")
            || q.starts_with("show me ")
            || q.starts_with("locate ")
            || q.contains("wo ist")
            || q.contains("wo sind")
            || q.contains("wo liegt")
            || q.contains("wo liegen")
            || q.contains("where is")
            || q.contains("where are")
            || q.contains("where did i")
            || q.contains("suche nach")
            || q.contains("finde meine")
            || q.contains("finde mein")
            || q.contains("find my")
    };

    let mut search_hits_opt: Option<Vec<serde_json::Value>> = if is_explicit_search_words
        || (word_count == 1
            && !is_question_or_chat
            && !is_studio_reflex
            && !is_spatial_niri
            && !is_declarative_intent)
    {
        Some(TalentRegistry::execute_perceptual_search(
            home_dir, query, 12,
        ))
    } else {
        None
    };

    let is_explicit_search_intent = is_explicit_search_words
        || (word_count == 1
            && !is_question_or_chat
            && search_hits_opt
                .as_ref()
                .map(|h| !h.is_empty())
                .unwrap_or(false));

    if is_explicit_search_intent {
        let search_hits = search_hits_opt
            .take()
            .unwrap_or_else(|| TalentRegistry::execute_perceptual_search(home_dir, query, 12));
        if !search_hits.is_empty() {
            if let Some(top) = search_hits.first() {
                if let Some(p) = top.get("path").and_then(|v| v.as_str()) {
                    store.record_recent_activity(Some(p), None);
                }
            }
            let msg = format!(
                "{} passende Dateien/Medien für »{}« gefunden.",
                search_hits.len(),
                query
            );
            return finalize_response(
                t0,
                1,
                "Stufe 1: Perzeptuelle Mediensuche",
                cfg.show_routing_telemetry,
                "agent_response",
                msg,
                search_hits,
                Vec::new(),
                None,
                None,
                has_undo,
                focused_app_id,
            );
        } else {
            let msg = format!(
                "Keine passenden Dateien oder Medien für »{}« im lokalen Index gefunden.",
                query
            );
            return finalize_response(
                t0,
                1,
                "Stufe 1: Perzeptuelle Mediensuche",
                cfg.show_routing_telemetry,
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

    // Fast-Path 2: Deterministic Ebene-A slots, multi-clause compounds, and direct
    // Studio / Spatial reflexes (< 20 ms, 0 HTTP calls to :8090), skipped when active
    // undo/discard feedback exists so semantic contradiction warnings run first.
    let has_feedback_entries = !FeedbackMemoryStore::new(home_dir)
        .load_summaries()
        .is_empty();
    if !live_typing_only
        && !is_readonly_mode
        && !is_lexical_question
        && !has_negation
        && !has_attachment
        && !is_declarative_intent
        && !has_feedback_entries
    {
        if let Some(resp) = super::decision_pipeline::try_execute_ebene_a_fast_path(
            t0,
            home_dir,
            query,
            focused.as_ref(),
            cfg.show_routing_telemetry,
            has_undo,
            focused_app_id.clone(),
        ) {
            return resp;
        }
        if !is_scheduled_request && !is_multi_talent && is_studio_reflex {
            if let Ok(msg) = TalentRegistry::execute_studio_media(home_dir, query) {
                return finalize_response(
                    t0,
                    1,
                    "Stufe 1: Studio & Ästhetik (Zone Grün)",
                    cfg.show_routing_telemetry,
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
        if !is_scheduled_request && !is_multi_talent && is_spatial_niri {
            if let Ok(msg) = TalentRegistry::execute_spatial_niri(query, focused.as_ref()) {
                return finalize_response(
                    t0,
                    1,
                    "Stufe 1: Niri Raumsteuerung (Zone Grün)",
                    cfg.show_routing_telemetry,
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

    // Semantic intent signal (EmbeddingGemma 2). Only queried after Stage 0, lexical
    // chitchat, and deterministic Ebene-A fast paths did not already resolve the prompt.
    let semantic_signal = (!live_typing_only)
        .then(|| crate::harness::layer4_intent::SemanticRouter::classify(home_dir, query));

    if let Some(sig) = &semantic_signal {
        if sig.is_semantic()
            && sig.kind_confidence >= crate::harness::layer4_intent::KIND_OVERRIDE_CONFIDENCE
        {
            is_question_or_chat = is_question_or_chat
                || sig.kind == crate::harness::layer4_intent::IntentKind::Question;
        }
    }

    if !live_typing_only
        && !has_negation
        && !has_attachment
        && semantic_signal.as_ref().is_some_and(|s| {
            s.is_semantic()
                && s.kind == crate::harness::layer4_intent::IntentKind::Chitchat
                && s.kind_confidence >= crate::harness::layer4_intent::KIND_OVERRIDE_CONFIDENCE
                && s.candidates.is_empty()
        })
    {
        return finalize_response(
            t0,
            1,
            "Stufe 1: Balo Direkt-Antwort (0 LLM-Tokens)",
            cfg.show_routing_telemetry,
            "agent_response",
            crate::harness::layer4_intent::chitchat_reply(query),
            Vec::new(),
            Vec::new(),
            None,
            None,
            has_undo,
            focused_app_id,
        );
    }

    let skip_fast_paths = is_question_or_chat || is_multi_talent || is_scheduled_request;

    if !live_typing_only
        && !skip_ambiguity_stages
        && !is_readonly_mode
        && !is_question_or_chat
        && !has_negation
    {
        let q_vec = semantic_signal
            .as_ref()
            .and_then(|s| s.query_vec.as_deref());
        if let Some(resp) = FeedbackMemoryStore::new(home_dir).maybe_build_contradiction_response(
            t0,
            query,
            q_vec,
            cfg.show_routing_telemetry,
            has_undo,
            focused_app_id.clone(),
        ) {
            return resp;
        }
    }

    if !live_typing_only
        && !is_readonly_mode
        && !is_question_or_chat
        && !has_negation
        && !has_attachment
        && !is_declarative_intent
        && (semantic_signal.as_ref().is_some_and(|s| s.is_semantic()) || has_feedback_entries)
    {
        if let Some(resp) = super::decision_pipeline::try_execute_decision_pipeline(
            t0,
            home_dir,
            query,
            semantic_signal.as_ref(),
            focused.as_ref(),
            cfg.show_routing_telemetry,
            has_undo,
            focused_app_id.clone(),
        ) {
            return resp;
        }
    }

    // Conversational Side-by-Side Window Arrangement (50% left, 50% right)
    let is_arrange_windows = !is_readonly_mode
        && (q_lower.contains("links") && q_lower.contains("rechts"))
        && (q_lower.contains("platzier")
            || q_lower.contains("arrangier")
            || q_lower.contains("nebeneinander")
            || q_lower.contains("pack")
            || q_lower.contains("stell")
            || q_lower.contains("öffne")
            || q_lower.starts_with("arrange "));

    if is_arrange_windows {
        if let Some((left_app, right_app)) = parse_arrange_window_apps(query) {
            if let Ok(msg) = TalentRegistry::execute_arrange_windows(&left_app, &right_app) {
                return finalize_response(
                    t0,
                    1,
                    "Stufe 1: Niri Fenster-Arrangement (50/50)",
                    cfg.show_routing_telemetry,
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

    // Multi-Artifact Spatial Spawning in Niri (M3.2)
    let is_spatial_workspace = !is_readonly_mode
        && (q_lower.starts_with("spatial_workspace")
            || q_lower.contains("3 spalten")
            || q_lower.contains("3-spalten")
            || q_lower.contains("2 spalten")
            || (q_lower.contains("layout")
                && (q_lower.contains("links")
                    || q_lower.contains("mitte")
                    || q_lower.contains("rechts")))
            || (q_lower.contains("arbeitsbereich")
                && (q_lower.contains("aufteilen") || q_lower.contains("arrangier"))));

    if !skip_fast_paths && is_spatial_workspace {
        if let Ok(msg) = TalentRegistry::execute_spatial_workspace(home_dir, query) {
            return finalize_response(
                t0,
                1,
                "Stufe 1: Niri Multi-Artifact Raum-Choreographie (M3.2)",
                cfg.show_routing_telemetry,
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

    // Zone Green Instant Studio/Media aesthetic action (Skipped in Read-Only Cognitive Mode, Negation, Attachment, or Multi-Talent)
    if !is_readonly_mode && !skip_fast_paths && !has_negation && !has_attachment && is_studio_reflex
    {
        if let Ok(msg) = TalentRegistry::execute_studio_media(home_dir, query) {
            return finalize_response(
                t0,
                1,
                "Stufe 1: Studio & Ästhetik (Zone Grün)",
                cfg.show_routing_telemetry,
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

    // Zone Green Instant Niri Spatial action (Skipped in Read-Only Cognitive Mode, Negation, Attachment, or Multi-Talent)
    if !is_readonly_mode
        && !skip_fast_paths
        && !has_negation
        && !has_attachment
        && is_spatial_niri
        && !is_declarative_intent
    {
        if let Ok(msg) = TalentRegistry::execute_spatial_niri(query, focused.as_ref()) {
            return finalize_response(
                t0,
                1,
                "Stufe 1: Niri Raumsteuerung (Zone Grün)",
                cfg.show_routing_telemetry,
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

    // Conversational Flow-Protection Intent (M3.3)
    let is_flow_protection_intent = !is_readonly_mode
        && (q_lower.contains("schütze meinen workflow")
            || q_lower.contains("schütze mein workflow")
            || q_lower.contains("render-schutz")
            || q_lower.contains("rendersschutz")
            || q_lower.contains("render schutz")
            || q_lower.contains("flow-schutz")
            || q_lower.contains("flow protection")
            || q_lower.contains("läuft gerade ein render")
            || q_lower.contains("läuft ein render")
            || q_lower.contains("rendert gerade"));

    if !skip_fast_paths && is_flow_protection_intent {
        if let Ok(msg) = TalentRegistry::execute_flow_protection(home_dir, query) {
            return finalize_response(
                t0,
                1,
                "Stufe 1: Stylus- & Render-Flow-Protection (M3.3)",
                cfg.show_routing_telemetry,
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

    // Conversational Project-Graph Intent (M3.1)
    let is_project_graph_intent = !is_readonly_mode
        && (q_lower.contains("welche dateien gehören zu")
            || q_lower.contains("verwandte dateien zu")
            || q_lower.contains("gehört zu projekt")
            || q_lower.contains("projekt graph"));

    if !skip_fast_paths && is_project_graph_intent {
        if let Ok(msg) = TalentRegistry::execute_project_graph(home_dir, query) {
            return finalize_response(
                t0,
                1,
                "Stufe 1: Co-Occurrence Projekt-Graph (M3.1)",
                cfg.show_routing_telemetry,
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

    // ══════════════════════════════════════════════════════════════════
    // STAGE 2: ConceptPlanner DAG & Bundled Declarative Transaction
    // ══════════════════════════════════════════════════════════════════
    let planner = GrammarDagPlanner;
    let dag_steps = planner.decompose_into_dag(query);
    if !is_readonly_mode && (is_declarative_intent || dag_steps.len() > 1 && is_declarative_intent)
    {
        match TalentRegistry::prepare_bundled_declarative_transaction(
            home_dir,
            query,
            focused.as_ref(),
        ) {
            Ok(bundle) => {
                FeedbackMemoryStore::new(home_dir).record_last_action(
                    query,
                    &bundle.tldr_summary,
                    Some("declarative_os"),
                    semantic_signal.as_ref().and_then(|s| s.query_vec.clone()),
                );
                return finalize_response(
                    t0,
                    2,
                    "Stufe 2: ConceptPlanner (Sammel-Transaktion)",
                    cfg.show_routing_telemetry,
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
                    2,
                    "Stufe 2: Safety Cage Diagnose",
                    cfg.show_routing_telemetry,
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

    // Balo-First Stage 1 Semantic Vector Routing & Catalog Index (0 LLM-Tokens):
    // Resolves clear talents, read-only telemetry/doctor queries, safe catalog toggles
    // (`intent-index.f32`), and vector-tie A/B disambiguation before waking Gemma 4.
    let sem_flags = super::route_semantic::SemanticRouteFlags {
        is_readonly_mode,
        is_question_or_chat: is_question_or_chat || is_lexical_question,
        is_multi_talent,
        is_scheduled_request,
        has_negation,
        skip_ambiguity_stages,
        has_attachment: super::route_semantic::query_has_media_attachment(query),
    };
    if let Some(resp) = super::route_semantic::try_execute_semantic_stage1(
        t0,
        home_dir,
        query,
        semantic_signal.as_ref(),
        focused.as_ref(),
        cfg.show_routing_telemetry,
        has_undo,
        focused_app_id.clone(),
        sem_flags,
    ) {
        return resp;
    }

    // Degraded fallback when no embedding worker answered: keyword-based A/B disambiguation.
    if !semantic_signal.as_ref().is_some_and(|s| s.is_semantic())
        && !has_negation
        && !skip_ambiguity_stages
        && !is_scheduled_request
    {
        if let Some(resp) = super::route_ab::try_degraded_ab_disambiguation(
            t0,
            query,
            &q_lower,
            cfg.show_routing_telemetry,
            has_undo,
            focused_app_id.clone(),
        ) {
            return resp;
        }
    }

    // Ambiguous Intent Check -> Interactive A/B Disambiguation!
    // Only trigger for single-word tokens that resemble potential package names (e.g. "htop", "vlc", "ripgrep")
    // NEVER trigger for multi-word queries or typos (e.g. "neues hintrgrnd", "mach wärmer")!
    if !skip_ambiguity_stages && !is_scheduled_request && !is_question_or_chat {
        if let Some(resp) = super::route_ab::try_single_word_pkg_disambiguation(
            t0,
            home_dir,
            query,
            cfg.show_routing_telemetry,
            has_undo,
            focused_app_id.clone(),
            &mut search_hits_opt,
        ) {
            return resp;
        }
    }

    let search_hits = search_hits_opt
        .unwrap_or_else(|| TalentRegistry::execute_perceptual_search(home_dir, query, 12));

    // ══════════════════════════════════════════════════════════════════
    // STAGE 2: Datengesteuerte Talent-Rezepte (talents.d, rein deterministisch)
    // ══════════════════════════════════════════════════════════════════
    // Bewusst erst NACH allen kuratierten Talenten: Rezepte sind eine erweiterbare
    // Bibliothek, kein Ersatz für spezifischeres Routing. Nur `green`-Rezepte laufen
    // ohne Bestätigung; Negation, Verbundaufträge, geplante Aufträge und der
    // Read-Only-Modus bleiben draußen.
    if !is_multi_talent
        && !has_negation
        && !is_scheduled_request
        && !super::route_stage0::is_conceptual_explanation_question(&q_lower)
    {
        use crate::harness::layer6_talents::recipes::{try_execute, RecipeAttempt};
        let message = match try_execute(home_dir, query, is_lexical_question, !is_readonly_mode) {
            RecipeAttempt::NoMatch => None,
            RecipeAttempt::Done(Ok(outcome)) => Some(crate::i18n::t_args(
                "recipe.result",
                &[("title", &outcome.title), ("output", &outcome.output)],
            )),
            RecipeAttempt::Done(Err(err)) => {
                Some(crate::i18n::t_args("recipe.error", &[("error", &err)]))
            }
            RecipeAttempt::NeedsConfirmation { title, .. } => {
                Some(crate::i18n::t_args("recipe.confirm", &[("title", &title)]))
            }
        };
        if let Some(message) = message {
            return finalize_response(
                t0,
                2,
                "Stufe 2: Talent-Rezept (talents.d)",
                cfg.show_routing_telemetry,
                "agent_response",
                message,
                Vec::new(),
                Vec::new(),
                None,
                None,
                has_undo,
                focused_app_id,
            );
        }
    }

    // ══════════════════════════════════════════════════════════════════
    // STAGE 3: Deep Reasoning LLM (On-Demand Standby Wakeup / LAN Offload)
    // ══════════════════════════════════════════════════════════════════
    execute_stage3_llm(Stage3Context {
        t0,
        home_dir,
        query,
        compute_endpoint: &cfg.compute_endpoint,
        show_routing_telemetry: cfg.show_routing_telemetry,
        cognitive_mode: firewall_verdict.cognitive_mode,
        is_question_or_chat,
        is_lexical_question,
        has_negation,
        has_undo,
        focused: focused.as_ref(),
        focused_app_id,
        blocked_app_ids: &blocked_ids,
        semantic_signal: semantic_signal.as_ref(),
        search_hits,
    })
}
