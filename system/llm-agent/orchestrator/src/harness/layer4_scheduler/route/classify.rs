//! Shared Stage-1 classification & single-spawn Niri window extraction helpers (`route.rs`, R-01).

use crate::harness::layer3_perception::FocusedWindowContext;

/// Extracts the currently focused window from an already-fetched `niri msg -j windows`
/// slice so Stage 3 never spawns `niri` a second time.
pub(super) fn focused_from_niri_windows(
    windows: &[serde_json::Value],
    blocked_app_ids: &[String],
) -> Option<FocusedWindowContext> {
    let val = windows
        .iter()
        .find(|w| w.get("is_focused").and_then(|v| v.as_bool()) == Some(true))?;
    let app_id = val
        .get("app_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let title = val
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let pid = val.get("pid").and_then(|v| v.as_u64());
    let workspace_id = val.get("workspace_id").and_then(|v| v.as_u64());

    let title_low = title.to_lowercase();
    let is_privacy_blocked = blocked_app_ids
        .iter()
        .any(|b| !b.is_empty() && app_id.eq_ignore_ascii_case(b))
        || title_low.contains("private browsing")
        || title_low.contains("inkognito")
        || title_low.contains("online-banking");

    Some(FocusedWindowContext {
        app_id,
        title,
        pid,
        workspace_id,
        is_privacy_blocked,
    })
}

pub(super) fn is_search_where_question(q_lower: &str) -> bool {
    q_lower.contains("wo ist")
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
        || q_lower.contains("show me")
}

pub(super) fn is_question_or_chat_prefix(q_lower: &str, is_search_where: bool) -> bool {
    (!is_search_where && q_lower.ends_with('?'))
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
        || q_lower.starts_with("tell me ")
}

pub(super) fn is_explicit_search_words(q_lower: &str) -> bool {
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
}

pub(super) fn is_arrange_windows_intent(q_lower: &str) -> bool {
    (q_lower.contains("links") && q_lower.contains("rechts"))
        && (q_lower.contains("platzier")
            || q_lower.contains("arrangier")
            || q_lower.contains("nebeneinander")
            || q_lower.contains("pack")
            || q_lower.contains("stell")
            || q_lower.contains("öffne")
            || q_lower.starts_with("arrange "))
}

pub(super) fn is_spatial_workspace_intent(q_lower: &str) -> bool {
    q_lower.starts_with("spatial_workspace")
        || q_lower.contains("3 spalten")
        || q_lower.contains("3-spalten")
        || q_lower.contains("2 spalten")
        || (q_lower.contains("layout")
            && (q_lower.contains("links")
                || q_lower.contains("mitte")
                || q_lower.contains("rechts")))
        || (q_lower.contains("arbeitsbereich")
            && (q_lower.contains("aufteilen") || q_lower.contains("arrangier")))
}

pub(super) fn is_flow_protection_intent(q_lower: &str) -> bool {
    q_lower.contains("schütze meinen workflow")
        || q_lower.contains("schütze mein workflow")
        || q_lower.contains("render-schutz")
        || q_lower.contains("rendersschutz")
        || q_lower.contains("render schutz")
        || q_lower.contains("flow-schutz")
        || q_lower.contains("flow protection")
        || q_lower.contains("läuft gerade ein render")
        || q_lower.contains("läuft ein render")
        || q_lower.contains("rendert gerade")
}

pub(super) fn is_project_graph_intent(q_lower: &str) -> bool {
    q_lower.contains("welche dateien gehören zu")
        || q_lower.contains("verwandte dateien zu")
        || q_lower.contains("gehört zu projekt")
        || q_lower.contains("projekt graph")
}

/// Returns `true` when `query` contains quote delimiters, semicolons, or closed-class
/// multi-clause conjunctions that make a single recipe match risky.
pub(super) fn has_quote_or_compound_for_recipe(query: &str, q_lower: &str) -> bool {
    if query
        .chars()
        .any(|c| matches!(c, ';' | '\'' | '"' | '«' | '»' | '„'))
    {
        return true;
    }
    [
        " und ", " and ", " aber ", " but ", " oder ", " or ", " danach ", " dann ", " then ",
        " но ", " или ",
    ]
    .iter()
    .any(|c| q_lower.contains(c))
}

/// Unified closed-class gate for Stage-2 `talents.d` recipes (ADR-0015 R2).
/// Prevents recipes from firing on negations, soft-refusals, conditionals, subjunctives,
/// questions, dictations, quotes, mixed clauses, attachments, scheduled requests, or
/// read-only cognitive mode.
#[allow(clippy::too_many_arguments)]
pub(super) fn can_enter_recipe_stage2(
    query: &str,
    q_lower: &str,
    is_readonly_mode: bool,
    is_multi_talent: bool,
    is_dictation: bool,
    has_negation: bool,
    is_conditional_or_refusal: bool,
    is_lexical_question: bool,
    is_question_or_chat: bool,
    is_scheduled_request: bool,
    has_attachment: bool,
    is_conceptual_explanation: bool,
) -> bool {
    !is_readonly_mode
        && !is_multi_talent
        && !is_dictation
        && !has_negation
        && !is_conditional_or_refusal
        && !is_lexical_question
        && !is_question_or_chat
        && !is_scheduled_request
        && !has_attachment
        && !is_conceptual_explanation
        && !has_quote_or_compound_for_recipe(query, q_lower)
}

#[cfg(test)]
mod tests {
    use super::can_enter_recipe_stage2;

    #[test]
    fn recipe_stage2_gate_blocks_all_unsafe_grammatical_classes() {
        let base = |q: &str| {
            can_enter_recipe_stage2(
                q,
                &q.to_lowercase(),
                false,
                false,
                false,
                false,
                false,
                false,
                false,
                false,
                false,
                false,
            )
        };
        assert!(base("echo hallo"));
        assert!(!base("wlan aus; echo x"));
        assert!(!base("datei 'ton aus.md'"));
        assert!(!base("wlan aus und zeig die zeit"));
        assert!(!base("ton aus aber mikro an"));
        assert!(!can_enter_recipe_stage2(
            "x", "x", true, false, false, false, false, false, false, false, false, false
        ));
        assert!(!can_enter_recipe_stage2(
            "x", "x", false, false, false, false, true, false, false, false, false, false
        ));
        assert!(!can_enter_recipe_stage2(
            "x", "x", false, false, false, false, false, true, false, false, false, false
        ));
        assert!(!can_enter_recipe_stage2(
            "x", "x", false, false, true, false, false, false, false, false, false, false
        ));
    }
}
