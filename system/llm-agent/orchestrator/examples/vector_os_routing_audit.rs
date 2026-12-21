//! Live embeddinggemma-2 Audit (read-only, keine Desktop-Aktionen).
//! Aufruf: `cargo run --example vector_os_routing_audit`

use balonixos_orchestrator::harness::layer4_intent::{
    contains_negation_polarity, IntentKind, SemanticRouter, KIND_OVERRIDE_CONFIDENCE,
};
use balonixos_orchestrator::harness::layer4_scheduler::route_semantic::{
    decide_semantic_route_with_vector_os, SemanticRouteFlags,
};
use balonixos_orchestrator::harness::layer6_talents::vector_os;

fn main() {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let anchors = vector_os::anchors_all();
    let prompts = [
        "fenster schwebend machen",
        "mach das fenster als floating",
        "niri übersicht öffnen",
        "spalte als tabs anzeigen",
        "fenster auf den rechten monitor schieben",
        "nächstes fenster in die spalte stapeln",
        "mikrofon stummschalten",
        "audio ausgang wechseln",
        "pipewire status anzeigen",
        "welche apps nutzen mein mikrofon?",
        "pipewire auf 128 samples studio latenz",
        "welcher song läuft gerade?",
        "nächster song",
        "musik pausieren",
        "welche fenster sind offen?",
        "farbpipette öffnen",
        "screenshot vom bereich machen",
        "dieses fenster als screencast ziel setzen",
        "niri config neu laden",
        "toggle window floating",
        "mute my microphone",
        "switch audio output device",
        // Negative controls (should NOT trigger mutating Stage-1 actions)
        "wie funktioniert floating in niri?",
        "was ist ein wayland compositor",
        "mach das mikrofon nicht stumm",
        "lautstärke auf 40 prozent",
    ];

    for q in prompts {
        let q_lower = q.to_lowercase();
        let sig = SemanticRouter::classify(&home, q);
        let q_vec = sig.query_vec.as_deref().expect("embedding worker offline");
        let scores = SemanticRouter::score_cached_anchors(&home, q_vec, &anchors);
        let is_q = balonixos_orchestrator::harness::layer4_intent::looks_like_question(&q_lower)
            || (sig.kind == IntentKind::Question
                && sig.kind_confidence >= KIND_OVERRIDE_CONFIDENCE);
        let flags = SemanticRouteFlags {
            is_readonly_mode: false,
            is_question_or_chat: is_q,
            is_multi_talent: false,
            is_scheduled_request: false,
            has_negation: contains_negation_polarity(q),
            skip_ambiguity_stages: false,
            has_attachment: balonixos_orchestrator::harness::layer4_scheduler::route_semantic::query_has_media_attachment(q),
        };
        let decision =
            decide_semantic_route_with_vector_os(q, Some(&sig), None, Some(&scores), flags);
        let top_cand = sig
            .candidates
            .first()
            .map(|c| format!("{}:{:.3}", c.talent_id, c.score))
            .unwrap_or_else(|| "-".into());
        let top_vec = scores
            .first()
            .map(|(id, s)| format!("{}:{:.3}", id, s))
            .unwrap_or_else(|| "-".into());
        println!(
            "{:<44} | kind={:?}({:.2}) is_q={:<5} | core={:<26} | vec={:<34} => {:?}",
            q, sig.kind, sig.kind_confidence, is_q, top_cand, top_vec, decision
        );
    }
}
