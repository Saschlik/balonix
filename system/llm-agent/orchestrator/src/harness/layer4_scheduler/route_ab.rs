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

/// Closed grammatical class (ADR-0015 R2): bare particles, polarity words, pronouns,
/// articles, conjunctions, prepositions, and question words must never trigger a package dialog.
pub(super) fn is_closed_grammatical_token(q_lower: &str) -> bool {
    matches!(
        q_lower,
        "an" | "aus"
            | "ein"
            | "ab"
            | "am"
            | "im"
            | "in"
            | "zu"
            | "ja"
            | "nein"
            | "nie"
            | "noch"
            | "nun"
            | "nur"
            | "und"
            | "oder"
            | "aber"
            | "denn"
            | "weil"
            | "dass"
            | "der"
            | "die"
            | "das"
            | "den"
            | "dem"
            | "des"
            | "eine"
            | "einer"
            | "einen"
            | "einem"
            | "ich"
            | "du"
            | "er"
            | "sie"
            | "es"
            | "wir"
            | "ihr"
            | "mir"
            | "dir"
            | "uns"
            | "wer"
            | "wie"
            | "was"
            | "wo"
            | "wann"
            | "warum"
            | "wieso"
            | "welche"
            | "welcher"
            | "welches"
            | "on"
            | "off"
            | "up"
            | "down"
            | "yes"
            | "no"
            | "not"
            | "ok"
            | "okay"
            | "hi"
            | "hey"
            | "or"
            | "if"
            | "so"
            | "is"
            | "are"
            | "be"
            | "do"
            | "to"
            | "at"
            | "by"
            | "it"
            | "me"
            | "we"
            | "my"
            | "the"
            | "and"
            | "but"
            | "for"
            | "with"
            | "why"
            | "how"
            | "who"
            | "what"
            | "where"
            | "when"
            | "which"
            | "stop"
            | "stopp"
            | "gut"
            | "mehr"
            | "weniger"
    )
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
    let q_low = query.trim().to_lowercase();
    let has_alpha = query.chars().any(|c| c.is_ascii_alphabetic());
    let is_possible_pkg_name = word_count == 1
        && !query.contains(' ')
        && has_alpha
        && !is_closed_grammatical_token(&q_low)
        && !crate::harness::layer4_intent::contains_negation_polarity(query)
        && !crate::harness::layer4_intent::is_chitchat(&q_low)
        && !crate::harness::layer4_intent::looks_like_question(&q_low)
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

#[cfg(test)]
mod tests {
    use super::is_closed_grammatical_token;

    #[test]
    fn closed_grammatical_tokens_are_rejected_as_packages() {
        for tok in [
            "an", "aus", "ein", "on", "off", "ja", "nein", "wer", "und", "stop",
        ] {
            assert!(is_closed_grammatical_token(tok), "should reject {tok}");
        }
        for pkg in ["rg", "fd", "jq", "htop", "ripgrep", "vlc"] {
            assert!(!is_closed_grammatical_token(pkg), "should allow {pkg}");
        }
    }
}
