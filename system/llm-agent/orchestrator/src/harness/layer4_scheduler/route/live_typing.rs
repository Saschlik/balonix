//! Live-Typing-Fastpath (aus route.rs extrahiert, R-01).
//!
//! Während des Tippens in der Omni-Bar: sofortige Datei-/Mediensuche starten,
//! ohne bei jedem Tastendruck `niri msg` zu spawnen oder Stage-Dateien zu schreiben.

use super::super::helpers::finalize_response;
use crate::harness::layer4_scheduler::types::HarnessRouteResponse;
use crate::harness::layer6_talents::TalentRegistry;
use std::time::Instant;

pub(super) fn live_typing_response(
    home_dir: &str,
    query: &str,
    t0: Instant,
    show_telemetry: bool,
) -> HarnessRouteResponse {
    let search_hits = TalentRegistry::execute_perceptual_search(home_dir, query, 12);
    let msg = if search_hits.is_empty() {
        "Tippe weiter für Dateisuche oder drücke Enter für Balo…".to_string()
    } else {
        format!(
            "{} Treffer im Index gefunden (Enter zum Öffnen)",
            search_hits.len()
        )
    };
    finalize_response(
        t0,
        1,
        "Stufe 1: Perzeptueller Index",
        show_telemetry,
        "agent_response",
        msg,
        search_hits,
        Vec::new(),
        None,
        None,
        false,
        None,
    )
}
