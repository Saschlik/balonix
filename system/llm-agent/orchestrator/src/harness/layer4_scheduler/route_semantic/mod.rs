//! Layer 4b: Balo-First Semantic Vector Routing & Catalog Index Matcher (Zero Token Output).
//!
//! Resolves as much as logically possible directly inside Balo using deterministic
//! rules + `embeddinggemma-2` cosine vectors (both the 16 Core Talents from
//! `layer4_intent` and the 129-action `state/generated/intent-index.f32`), before
//! waking `gemma-4-e2b` in Stage 3.
//!
//! Safety & anti-cheat invariants (ADR-0015):
//! - Never executes an action when negation polarity (`nicht`, `kein`, `ohne`, …)
//!   is present (`unknown / negated => escalate`).
//! - Never guesses on semantic ties (`< margin` => A/B disambiguation).
//! - Read-only talents (`hardware_telemetry`, `hardware_doctor`, `project_graph`)
//!   may run in `ReadOnlyCognitive` and for questions; mutating actions require
//!   `!is_readonly_mode && !is_question_or_chat && kind == IntentKind::Action`.

mod catalog_index;
mod exec;
mod polarity;
pub mod rerank;

use crate::harness::layer4_intent::vector_head::active_verified_head;
use crate::harness::layer4_intent::{
    chitchat_reply, contains_conditional_or_soft_refusal, is_chitchat, IntentKind, IntentSignal,
    IntentSource, AMBIGUITY_MARGIN, KIND_OVERRIDE_CONFIDENCE,
};
use crate::harness::layer6_talents::vector_os::{self, VectorOsSpec};
use crate::harness::layer6_talents::TalentRegistry;

pub use catalog_index::{
    match_catalog_vectors, match_catalog_vectors_with_thresholds, CatalogEntryMeta,
    CatalogItemVector, CatalogVectorIndex,
};
pub(super) use exec::{execute_catalog_action, try_execute_semantic_stage1};

/// Minimum cosine similarity before emitting a Vector A/B ambiguity dialog across Core Talents.
/// Strictly above `embeddinggemma-2`'s ~0.70–0.76 anisotropic noise baseline.
pub const TALENT_AMBIGUITY_FLOOR: f32 = 0.78;
/// Minimum cosine similarity for direct Stage-1 read-only talent execution.
pub const STAGE1_READONLY_FLOOR: f32 = 0.62;
/// Minimum cosine similarity for direct Stage-1 mutating talent execution.
pub const STAGE1_ACTION_FLOOR: f32 = 0.64;
/// Minimum cosine similarity for direct Stage-1 Vector-OS tool execution (`vector_os.rs`).
/// Calibrated against live `embeddinggemma-2` cosine distribution (anisotropic baseline ~0.70–0.76).
pub const VECTOR_OS_DIRECT_FLOOR: f32 = 0.78;
/// High-confidence Vector-OS threshold that can break a vague Core-Talent tie.
pub const VECTOR_OS_TIE_BREAKER_FLOOR: f32 = 0.79;
/// Minimum cosine similarity for domain-scoped fallback after a Stage-1 parent talent declines.
pub const VECTOR_OS_SUBACTION_FLOOR: f32 = 0.75;
/// Minimum gap between top-1 and top-2 Vector-OS actions to avoid A/B disambiguation.
pub const VECTOR_OS_TIE_MARGIN: f32 = 0.02;
/// Minimum cosine similarity for direct Stage-1 catalog toggle execution (`intent-index.f32`).
/// Set strictly above `embeddinggemma-2` anisotropic baseline (~0.70–0.76) to prevent false-positive toggles.
pub const CATALOG_DIRECT_FLOOR: f32 = 0.83;
/// Minimum gap between top-1 and top-2 catalog actions to avoid A/B disambiguation.
pub const CATALOG_TIE_MARGIN: f32 = 0.03;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticDecision {
    ChitchatReply(String),
    TalentAmbiguous {
        a_id: String,
        a_title: String,
        b_id: String,
        b_title: String,
    },
    CatalogAmbiguous {
        a_id: String,
        a_title: String,
        b_id: String,
        b_title: String,
    },
    VectorOsAmbiguous {
        a_id: String,
        a_title: String,
        b_id: String,
        b_title: String,
    },
    TalentDirect {
        talent_id: String,
    },
    VectorOsAction {
        action_id: String,
        title: String,
    },
    CatalogAction {
        action_id: String,
        title: String,
    },
    None,
}

#[derive(Debug, Clone, Copy)]
pub struct SemanticRouteFlags {
    pub is_readonly_mode: bool,
    pub is_question_or_chat: bool,
    pub is_multi_talent: bool,
    pub is_scheduled_request: bool,
    pub has_negation: bool,
    pub skip_ambiguity_stages: bool,
    pub has_attachment: bool,
}

/// Closed technical media-attachment detector (paths, URIs, `data:` URLs).
/// Never inspects open-class natural language words — only technical attachment markers.
pub fn query_has_media_attachment(query: &str) -> bool {
    const MEDIA_EXTENSIONS: &[&str] = &[
        ".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".tif", ".tiff", ".svg", ".avif",
        ".heic", ".wav", ".mp3", ".flac", ".ogg", ".m4a", ".mp4", ".mkv", ".webm",
    ];
    let lower = query.to_lowercase();
    if lower.contains("data:image/") || lower.contains("data:audio/") {
        return true;
    }
    lower.split_whitespace().any(|raw| {
        let tok = raw.trim_matches(|c: char| {
            matches!(c, '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';' | '.')
        });
        (tok.contains('/') || tok.starts_with("file://") || tok.starts_with("~/"))
            && MEDIA_EXTENSIONS.iter().any(|ext| tok.ends_with(ext))
    })
}

fn is_readonly_stage1_talent(id: &str) -> bool {
    matches!(
        id,
        "hardware_telemetry" | "hardware_doctor" | "project_graph"
    )
}

fn is_action_stage1_talent(id: &str) -> bool {
    matches!(
        id,
        "studio_media" | "spatial_niri" | "flow_protection" | "perceptual_search"
    )
}

fn query_has_numeric_param(query: &str) -> bool {
    query.chars().any(|c| c.is_ascii_digit())
}

fn spec_allowed_with_numeric_param(spec: &VectorOsSpec) -> bool {
    spec.is_readonly || spec.id.starts_with("pw.quantum_")
}

/// Pure selector over pre-scored `(vector_os_id, cosine_score)` pairs.
/// Enforces read-only/mutating gates, numeric-parameter protection, and A/B tie detection.
pub fn match_vector_os_scores(
    scored: &[(&str, f32)],
    allow_mutating: bool,
    allow_readonly: bool,
    has_numeric_param: bool,
    floor: f32,
    tie_margin: f32,
) -> Option<SemanticDecision> {
    let mut eligible: Vec<(&'static VectorOsSpec, f32)> = Vec::new();
    for &(id, score) in scored {
        let Some(spec) = vector_os::find_spec(id) else {
            continue;
        };
        if spec.is_readonly && !allow_readonly {
            continue;
        }
        if !spec.is_readonly && !allow_mutating {
            continue;
        }
        if has_numeric_param && !spec_allowed_with_numeric_param(spec) {
            continue;
        }
        eligible.push((spec, score));
    }
    eligible.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let (top_spec, top_score) = *eligible.first()?;
    if top_score < floor {
        return None;
    }

    if let Some(&(second_spec, second_score)) = eligible.get(1) {
        if (top_score - second_score) < tie_margin {
            return Some(SemanticDecision::VectorOsAmbiguous {
                a_id: top_spec.id.to_string(),
                a_title: top_spec.title_de.to_string(),
                b_id: second_spec.id.to_string(),
                b_title: second_spec.title_de.to_string(),
            });
        }
    }

    Some(SemanticDecision::VectorOsAction {
        action_id: top_spec.id.to_string(),
        title: top_spec.title_de.to_string(),
    })
}

/// Pure Balo-first routing decision over `IntentSignal` and optional catalog vector index.
pub fn decide_semantic_route(
    query: &str,
    signal: Option<&IntentSignal>,
    catalog: Option<&CatalogVectorIndex>,
    flags: SemanticRouteFlags,
) -> SemanticDecision {
    decide_semantic_route_with_vector_os(query, signal, catalog, None, flags)
}

/// Pure Balo-first routing decision over `IntentSignal`, optional catalog vector index,
/// and optional pre-scored direct Vector-OS tools (Wayland/Niri, PipeWire, MPRIS).
pub fn decide_semantic_route_with_vector_os(
    query: &str,
    signal: Option<&IntentSignal>,
    catalog: Option<&CatalogVectorIndex>,
    vector_os_scores: Option<&[(&str, f32)]>,
    flags: SemanticRouteFlags,
) -> SemanticDecision {
    if flags.has_attachment || flags.is_multi_talent || flags.is_scheduled_request {
        return SemanticDecision::None;
    }

    let q_lower = query.trim().to_lowercase();
    if !flags.has_negation
        && (is_chitchat(&q_lower)
            || signal.is_some_and(|s| {
                s.is_semantic()
                    && s.kind == IntentKind::Chitchat
                    && s.kind_confidence >= KIND_OVERRIDE_CONFIDENCE
                    && s.candidates.is_empty()
            }))
    {
        return SemanticDecision::ChitchatReply(chitchat_reply(query));
    }

    if flags.has_negation || contains_conditional_or_soft_refusal(query) {
        return SemanticDecision::None;
    }

    let Some(sig) = signal else {
        return SemanticDecision::None;
    };
    if !sig.is_semantic() {
        return SemanticDecision::None;
    }
    // ADR-0015 R5: `requires = "interpretation"` (Escalate) is NEVER converted back into an action.
    if sig.kind == IntentKind::Escalate {
        return SemanticDecision::None;
    }

    let calibrated_head = (sig.source == IntentSource::VectorHead)
        .then(active_verified_head)
        .flatten();
    let (direct_floor, ambig_floor, tie_margin, cat_direct_floor, cat_tie_margin) =
        if let Some(h) = calibrated_head.as_deref() {
            (
                h.calibration.metric_direct_floor,
                h.calibration.metric_ambiguity_floor,
                h.calibration.metric_min_margin,
                h.calibration.metric_direct_floor,
                h.calibration.metric_min_margin,
            )
        } else {
            (
                VECTOR_OS_DIRECT_FLOOR,
                TALENT_AMBIGUITY_FLOOR,
                VECTOR_OS_TIE_MARGIN,
                CATALOG_DIRECT_FLOOR,
                CATALOG_TIE_MARGIN,
            )
        };
    let talent_action_floor = calibrated_head
        .as_deref()
        .map(|h| h.calibration.metric_direct_floor)
        .unwrap_or(STAGE1_ACTION_FLOOR);
    let talent_ro_floor = calibrated_head
        .as_deref()
        .map(|h| h.calibration.metric_direct_floor)
        .unwrap_or(STAGE1_READONLY_FLOOR);
    let vec_tie_breaker_floor = calibrated_head
        .as_deref()
        .map(|h| h.calibration.metric_direct_floor)
        .unwrap_or(VECTOR_OS_TIE_BREAKER_FLOOR);
    let talent_margin = calibrated_head
        .as_deref()
        .map(|h| h.calibration.metric_min_margin)
        .unwrap_or(AMBIGUITY_MARGIN);

    let has_num = query_has_numeric_param(query);
    let is_question_effective = flags.is_question_or_chat || sig.kind == IntentKind::Question;
    // Even a narrow-margin `Question` or `Chitchat` signal (e.g. capped below KIND_OVERRIDE_CONFIDENCE)
    // must block mutating Stage-1 actions — never guess when mood leans non-imperative.
    let semantic_blocks_mutation = matches!(
        sig.kind,
        IntentKind::Question | IntentKind::Chitchat | IntentKind::Escalate
    );
    let can_mutate =
        !flags.is_readonly_mode && !flags.is_question_or_chat && !semantic_blocks_mutation;

    let filtered_vec_storage: Option<Vec<(&str, f32)>> = vector_os_scores.map(|raw| {
        raw.iter()
            .copied()
            .filter(|&(id, _)| {
                vector_os::find_spec(id).is_some_and(|sp| {
                    polarity::spec_compatible_with_intent(
                        sp,
                        &q_lower,
                        has_num,
                        is_question_effective,
                    )
                })
            })
            .collect()
    });
    let vector_os_scores = filtered_vec_storage.as_deref();

    // 0. Read-only Vector-OS inspection (PipeWire status/streams, open Niri windows, now playing).
    if let Some(scores) = vector_os_scores {
        let top_ro_vec_score = scores
            .iter()
            .filter_map(|&(id, s)| {
                vector_os::find_spec(id)
                    .filter(|sp| sp.is_readonly)
                    .map(|_| s)
            })
            .fold(f32::NEG_INFINITY, f32::max);
        let top_mut_vec_score = if can_mutate {
            scores
                .iter()
                .filter_map(|&(id, s)| {
                    vector_os::find_spec(id)
                        .filter(|sp| {
                            !sp.is_readonly && (!has_num || spec_allowed_with_numeric_param(sp))
                        })
                        .map(|_| s)
                })
                .fold(f32::NEG_INFINITY, f32::max)
        } else {
            f32::NEG_INFINITY
        };
        let top_ro_core_score = sig
            .top_candidate()
            .filter(|c| is_readonly_stage1_talent(&c.talent_id))
            .map(|c| c.score)
            .unwrap_or(f32::NEG_INFINITY);

        if top_ro_vec_score >= direct_floor
            && top_ro_vec_score >= top_mut_vec_score
            && top_ro_vec_score >= top_ro_core_score
        {
            if let Some(decision) =
                match_vector_os_scores(scores, false, true, has_num, direct_floor, tie_margin)
            {
                match decision {
                    SemanticDecision::VectorOsAmbiguous { .. } if flags.skip_ambiguity_stages => {}
                    other => return other,
                }
            }
        }
    }

    // 1. Vector A/B Ambiguity across Core Talents.
    if !flags.skip_ambiguity_stages
        && !flags.is_question_or_chat
        && !flags.is_readonly_mode
        && sig.candidates.len() >= 2
        && sig.is_ambiguous(talent_margin)
    {
        if can_mutate {
            if let Some(scores) = vector_os_scores {
                if let Some(decision) = match_vector_os_scores(
                    scores,
                    true,
                    false,
                    has_num,
                    vec_tie_breaker_floor,
                    tie_margin,
                ) {
                    return decision;
                }
            }
        }
        let a = &sig.candidates[0];
        let b = &sig.candidates[1];
        if can_mutate
            && sig.kind == IntentKind::Action
            && a.score >= ambig_floor
            && b.score >= (ambig_floor - 0.04).max(0.0)
        {
            let talents = TalentRegistry::core_talents();
            let name_of = |id: &str| -> String {
                talents
                    .iter()
                    .find(|t| t.id == id)
                    .map(|t| t.name_de.clone())
                    .unwrap_or_else(|| id.to_string())
            };
            return SemanticDecision::TalentAmbiguous {
                a_id: a.talent_id.clone(),
                a_title: name_of(&a.talent_id),
                b_id: b.talent_id.clone(),
                b_title: name_of(&b.talent_id),
            };
        }
    }

    // 2. Unambiguous Core Talent routing.
    if !sig.is_ambiguous(talent_margin) {
        if let Some(top) = sig.top_candidate() {
            if is_readonly_stage1_talent(&top.talent_id) && top.score >= talent_ro_floor {
                return SemanticDecision::TalentDirect {
                    talent_id: top.talent_id.clone(),
                };
            }
            if can_mutate
                && is_action_stage1_talent(&top.talent_id)
                && top.score >= talent_action_floor
            {
                return SemanticDecision::TalentDirect {
                    talent_id: top.talent_id.clone(),
                };
            }
        }
    }

    // 3. Direct Vector-OS tools (Wayland/Niri, PipeWire, MPRIS) — zero LLM tokens.
    if can_mutate {
        if let Some(scores) = vector_os_scores {
            if let Some(decision) =
                match_vector_os_scores(scores, true, false, has_num, direct_floor, tie_margin)
            {
                match decision {
                    SemanticDecision::VectorOsAmbiguous { .. } if flags.skip_ambiguity_stages => {}
                    other => return other,
                }
            }
        }
    }

    // 4. Catalog vector matching (`intent-index.f32`).
    if can_mutate {
        if let (Some(q_vec), Some(cat)) = (sig.query_vec.as_deref(), catalog) {
            if let Some(decision) =
                match_catalog_vectors_with_thresholds(q_vec, cat, cat_direct_floor, cat_tie_margin)
            {
                match decision {
                    SemanticDecision::CatalogAmbiguous { .. } if flags.skip_ambiguity_stages => {}
                    other => return other,
                }
            }
        }
    }

    SemanticDecision::None
}

#[cfg(test)]
mod tests;
