//! Degraded keyword & single-word package A/B disambiguation helpers for Layer 4 route.

use super::helpers::finalize_response;
use super::types::{AbChoiceOption, HarnessRouteResponse};
use crate::harness::layer6_talents::TalentRegistry;
use std::time::Instant;

#[allow(clippy::too_many_arguments)]
pub(super) fn try_degraded_ab_disambiguation(
    t0: Instant,
    query: &str,
    q_lower: &str,
    show_routing_telemetry: bool,
    has_undo: bool,
    focused_app_id: Option<String>,
) -> Option<HarnessRouteResponse> {
    let mut talent_scores: Vec<(String, String, f32)> = Vec::new();
    for t in TalentRegistry::core_talents() {
        let mut hits = 0usize;
        for kw in &t.semantic_keywords {
            let matches_kw = if kw.contains(' ') {
                q_lower.contains(kw)
            } else if kw == "bild" {
                q_lower
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|w| w == "bild")
            } else {
                q_lower
                    .split(|c: char| !c.is_alphanumeric() && c != '-')
                    .any(|w| w == kw || (kw.len() >= 5 && w.starts_with(kw)))
            };
            if matches_kw {
                hits += 1;
            }
        }
        if hits > 0 {
            talent_scores.push((t.id, t.name_de, (hits as f32) * 0.42));
        }
    }
    talent_scores.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));

    if talent_scores.len() >= 2 && (talent_scores[0].2 - talent_scores[1].2).abs() < 0.15 {
        let t_a = &talent_scores[0];
        let t_b = &talent_scores[1];
        let ab_options = vec![
            AbChoiceOption {
                slot: "A".to_string(),
                talent_id: t_a.0.clone(),
                label: t_a.1.clone(),
                execute_query: query.to_string(),
            },
            AbChoiceOption {
                slot: "B".to_string(),
                talent_id: t_b.0.clone(),
                label: t_b.1.clone(),
                execute_query: query.to_string(),
            },
        ];
        return Some(finalize_response(
            t0,
            1,
            "Stufe 1: A/B-Disambiguierung (Semantisches Patt)",
            show_routing_telemetry,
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
        ));
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub(super) fn try_single_word_pkg_disambiguation(
    t0: Instant,
    home_dir: &str,
    query: &str,
    show_routing_telemetry: bool,
    has_undo: bool,
    focused_app_id: Option<String>,
    search_hits_opt: &mut Option<Vec<serde_json::Value>>,
) -> Option<HarnessRouteResponse> {
    let word_count = query.split_whitespace().count();
    let is_possible_pkg_name = word_count == 1
        && !query.contains(' ')
        && query
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && query.len() >= 2
        && query.len() <= 32;

    if is_possible_pkg_name
        && search_hits_opt
            .get_or_insert_with(|| TalentRegistry::execute_perceptual_search(home_dir, query, 12))
            .is_empty()
    {
        let ab_options = vec![
            AbChoiceOption {
                slot: "A".to_string(),
                talent_id: "declarative_os".to_string(),
                label: format!("Paket »{}« deklarativ installieren", query),
                execute_query: format!("installiere {}", query),
            },
            AbChoiceOption {
                slot: "B".to_string(),
                talent_id: "deep_llm".to_string(),
                label: format!("Balo zu »{}« befragen", query),
                execute_query: query.to_string(),
            },
        ];
        return Some(finalize_response(
            t0,
            1,
            "Stufe 1: A/B-Disambiguierung",
            show_routing_telemetry,
            "agent_response",
            format!(
                "Meintest du A oder B für »{}«? (Wahl wird für die Zukunft gelernt)",
                query
            ),
            Vec::new(),
            ab_options,
            None,
            None,
            has_undo,
            focused_app_id,
        ));
    }
    None
}
