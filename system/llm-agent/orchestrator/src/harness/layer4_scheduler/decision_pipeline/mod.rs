//! Layer 4 Decision-First Pipeline (ADR-0020, Welle 1 & Welle 2).
//!
//! Bridges deterministic Rust slot parsing (`Ebene A`) and `embeddinggemma-2`
//! semantic talent selection (`Ebene B`, 0 MB VRAM) before waking `gemma-4-e2b`
//! (`Ebene C`):
//!
//! 1. Splits compound multi-clause commands (`"und"`, `";"`, `","`) while
//!    preserving non-compound phrases (`1h 30m`, side-by-side `links und rechts`).
//! 2. Propagates domain context (`Helligkeit`) and pronominal monitor complements
//!    (`"beide anderen"`, `"übrige"`) across sequential steps.
//! 3. Enforces the **All-or-Escalate** invariant: if any clause in a compound
//!    prompt cannot be cleanly typed, executes *nothing* and escalates to Gemma 4.

mod wave1_slots;
mod wave2_slots;

use std::time::Instant;

use super::helpers::finalize_response;
use super::types::HarnessRouteResponse;
use crate::harness::layer3_perception::FocusedWindowContext;
use crate::harness::layer4_intent::{
    contains_negation_polarity, IntentKind, IntentSignal, AMBIGUITY_MARGIN,
};
use crate::harness::layer6_talents::apps;
use crate::harness::layer6_talents::calendar_web::{self, CalendarWebIntent};
use crate::harness::layer6_talents::clock_app::{self, ClockAppIntent};
use crate::harness::layer6_talents::connectivity::{self, ConnectivityIntent};
use crate::harness::layer6_talents::scenes::{self, SceneIntent};
use crate::harness::layer6_talents::studio;
use crate::harness::layer6_talents::time_tracker::{self, TimeTrackerIntent};
use crate::harness::layer6_talents::unit_calc::{self, UnitCalcIntent};
use crate::harness::layer6_talents::vector_os;

/// Minimum `embeddinggemma-2` cosine score to allow a talent slot without an explicit cue word.
pub(super) const DECISION_TALENT_FLOOR: f32 = 0.62;

#[derive(Debug, Clone, PartialEq)]
pub enum DecisionStep {
    Brightness { clause: String },
    StudioMedia { clause: String },
    Clock(ClockAppIntent),
    Scene(SceneIntent),
    Connectivity(ConnectivityIntent),
    TimeTracker(TimeTrackerIntent),
    UnitCalc(UnitCalcIntent),
    CalendarWeb(CalendarWebIntent),
    MediaPlayback(String),
    DisplayPowerOff,
    VectorOs(&'static str),
}

#[derive(Debug, Clone, PartialEq)]
pub struct DecisionPlan {
    pub steps: Vec<DecisionStep>,
    pub is_multi_clause: bool,
}

fn is_side_by_side_arrange(q_lower: &str) -> bool {
    q_lower.contains("links")
        && q_lower.contains("rechts")
        && (q_lower.contains("platzier")
            || q_lower.contains("arrangier")
            || q_lower.contains("nebeneinander")
            || q_lower.contains("pack")
            || q_lower.contains("stell")
            || q_lower.contains("öffne")
            || q_lower.starts_with("arrange "))
}

fn ends_with_duration_unit(left: &str) -> bool {
    let last = left.split_whitespace().last().unwrap_or("").to_lowercase();
    let trimmed = last.trim_end_matches(|c: char| !c.is_alphanumeric());
    matches!(
        trimmed,
        "h" | "std"
            | "stunde"
            | "stunden"
            | "hour"
            | "hours"
            | "m"
            | "min"
            | "minute"
            | "minuten"
            | "minutes"
    )
}

fn starts_with_duration_fragment(right: &str) -> bool {
    let mut it = right.split_whitespace();
    let Some(first) = it.next() else {
        return false;
    };
    let clean = first.trim_matches(|c: char| !c.is_alphanumeric());
    if let Some(idx) = clean.find(|c: char| !c.is_ascii_digit()) {
        if idx > 0 {
            let unit = clean[idx..].to_lowercase();
            return matches!(
                unit.as_str(),
                "s" | "sek" | "sec" | "sekunden" | "m" | "min" | "minuten"
            );
        }
    }
    if clean.chars().all(|c| c.is_ascii_digit()) && !clean.is_empty() {
        if let Some(second) = it.next() {
            let u = second
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase();
            return matches!(
                u.as_str(),
                "s" | "sek"
                    | "sec"
                    | "sekunde"
                    | "sekunden"
                    | "seconds"
                    | "m"
                    | "min"
                    | "minute"
                    | "minuten"
                    | "minutes"
            );
        }
    }
    false
}

/// Splits a compound command on closed conjunctions (`;`, `,`, `und`, `and`, `&`)
/// without breaking durations (`"1 Stunde und 30 Minuten"`) or 50/50 window arrangements.
pub fn split_clauses(query: &str) -> Vec<String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let q_low = trimmed.to_lowercase();
    if is_side_by_side_arrange(&q_low) {
        return vec![trimmed.to_string()];
    }

    let mut clauses: Vec<String> = Vec::new();
    let mut start = 0usize;
    let bytes = trimmed.as_bytes();
    let mut i = 0usize;

    while i < trimmed.len() {
        let rest = &trimmed[i..];
        let rest_low = rest.to_lowercase();

        let sep_len = if rest.starts_with(';') || rest.starts_with(',') {
            Some(1)
        } else if rest_low.starts_with(" und ") || rest_low.starts_with(" and ") {
            let left = &trimmed[start..i];
            let right = &trimmed[i + 5..];
            if ends_with_duration_unit(left) && starts_with_duration_fragment(right) {
                None
            } else {
                Some(5)
            }
        } else if rest.starts_with(" & ") {
            Some(3)
        } else {
            None
        };

        if let Some(len) = sep_len {
            let part = trimmed[start..i].trim();
            if !part.is_empty() {
                clauses.push(part.to_string());
            }
            i += len;
            start = i;
            continue;
        }

        let ch_len = if bytes[i] < 0x80 {
            1
        } else {
            rest.chars().next().map(|c| c.len_utf8()).unwrap_or(1)
        };
        i += ch_len;
    }

    let tail = trimmed[start..].trim();
    if !tail.is_empty() {
        clauses.push(tail.to_string());
    }

    if (2..=4).contains(&clauses.len()) {
        clauses
    } else {
        vec![trimmed.to_string()]
    }
}

fn decision_favors(signal: Option<&IntentSignal>, target_id: &str) -> bool {
    signal.is_some_and(|s| {
        s.is_semantic()
            && !s.is_ambiguous(AMBIGUITY_MARGIN)
            && s.kind == IntentKind::Action
            && s.top_candidate()
                .is_some_and(|c| c.talent_id == target_id && c.score >= DECISION_TALENT_FLOOR)
    })
}

fn parse_compound_clause(
    home_dir: &str,
    clause: &str,
    shared_brightness: bool,
) -> Option<DecisionStep> {
    if wave2_slots::parse_display_power_off_clause(clause).is_some() {
        return Some(DecisionStep::DisplayPowerOff);
    }
    if let Some(vec_id) = wave2_slots::parse_desktop_vector_os_clause(clause) {
        return Some(DecisionStep::VectorOs(vec_id));
    }
    if let Some(step) = wave1_slots::parse_studio_clause(clause, shared_brightness) {
        return Some(step);
    }
    if let Some(tt) = wave2_slots::parse_time_tracker_clause(clause, false) {
        return Some(DecisionStep::TimeTracker(tt));
    }
    if let Some(clock_intent) = wave1_slots::parse_clock_clause(clause, false) {
        return Some(DecisionStep::Clock(clock_intent));
    }
    if let Some(scene_intent) = wave1_slots::parse_scene_clause(home_dir, clause, false) {
        return Some(DecisionStep::Scene(scene_intent));
    }
    if let Some(conn) = wave2_slots::parse_connectivity_clause(clause, false) {
        return Some(DecisionStep::Connectivity(conn));
    }
    if let Some(calc) = wave2_slots::parse_unit_calc_clause(clause, false) {
        return Some(DecisionStep::UnitCalc(calc));
    }
    if let Some(cal) = wave2_slots::parse_calendar_clause(clause, false) {
        return Some(DecisionStep::CalendarWeb(cal));
    }
    wave2_slots::parse_media_playback_clause(clause, false).map(DecisionStep::MediaPlayback)
}

/// Plans a query via Ebene A (typed Rust slots) + Ebene B (`embeddinggemma-2` decision signal).
///
/// Enforces the **All-or-Escalate** invariant: compound queries only execute here when EVERY
/// clause resolves to a typed [`DecisionStep`].
pub fn plan_decision_pipeline(
    home_dir: &str,
    query: &str,
    semantic_signal: Option<&IntentSignal>,
) -> Option<DecisionPlan> {
    let trimmed = query.trim();
    if trimmed.is_empty() || contains_negation_polarity(trimmed) {
        return None;
    }

    let clauses = split_clauses(trimmed);
    if clauses.is_empty() {
        return None;
    }

    if clauses.len() >= 2 {
        let shared_brightness = wave1_slots::infer_shared_brightness_context(&clauses);
        let mut steps = Vec::with_capacity(clauses.len());

        for clause in &clauses {
            if contains_negation_polarity(clause) {
                return None;
            }
            // All-or-Escalate: never partially execute a mixed prompt.
            steps.push(parse_compound_clause(home_dir, clause, shared_brightness)?);
        }

        return Some(DecisionPlan {
            steps,
            is_multi_clause: true,
        });
    }

    let single = &clauses[0];
    let favors_tracker = decision_favors(semantic_signal, "time_tracker");
    if let Some(tt) = wave2_slots::parse_time_tracker_clause(single, favors_tracker) {
        return Some(DecisionPlan {
            steps: vec![DecisionStep::TimeTracker(tt)],
            is_multi_clause: false,
        });
    }

    let favors_clock = decision_favors(semantic_signal, "balonix_clock");
    if let Some(clock_intent) = wave1_slots::parse_clock_clause(single, favors_clock) {
        return Some(DecisionPlan {
            steps: vec![DecisionStep::Clock(clock_intent)],
            is_multi_clause: false,
        });
    }

    let favors_scene = decision_favors(semantic_signal, "workspace_scenes");
    if let Some(scene_intent) = wave1_slots::parse_scene_clause(home_dir, single, favors_scene) {
        return Some(DecisionPlan {
            steps: vec![DecisionStep::Scene(scene_intent)],
            is_multi_clause: false,
        });
    }

    let favors_conn = decision_favors(semantic_signal, "connectivity_power");
    if let Some(conn) = wave2_slots::parse_connectivity_clause(single, favors_conn) {
        return Some(DecisionPlan {
            steps: vec![DecisionStep::Connectivity(conn)],
            is_multi_clause: false,
        });
    }

    let favors_calc = decision_favors(semantic_signal, "unit_calc");
    if let Some(calc) = wave2_slots::parse_unit_calc_clause(single, favors_calc) {
        return Some(DecisionPlan {
            steps: vec![DecisionStep::UnitCalc(calc)],
            is_multi_clause: false,
        });
    }

    let favors_cal = decision_favors(semantic_signal, "calendar_notes_web");
    if let Some(cal) = wave2_slots::parse_calendar_clause(single, favors_cal) {
        return Some(DecisionPlan {
            steps: vec![DecisionStep::CalendarWeb(cal)],
            is_multi_clause: false,
        });
    }

    if wave2_slots::parse_display_power_off_clause(single).is_some() {
        return Some(DecisionPlan {
            steps: vec![DecisionStep::DisplayPowerOff],
            is_multi_clause: false,
        });
    }

    if let Some(vec_id) = wave2_slots::parse_desktop_vector_os_clause(single) {
        return Some(DecisionPlan {
            steps: vec![DecisionStep::VectorOs(vec_id)],
            is_multi_clause: false,
        });
    }

    let favors_media = decision_favors(semantic_signal, "apps_media");
    if let Some(verb) = wave2_slots::parse_media_playback_clause(single, favors_media) {
        return Some(DecisionPlan {
            steps: vec![DecisionStep::MediaPlayback(verb)],
            is_multi_clause: false,
        });
    }

    None
}

/// Executes deterministic Ebene-A single/compound plans with zero embedding HTTP calls.
#[allow(clippy::too_many_arguments)]
pub fn try_execute_ebene_a_fast_path(
    t0: Instant,
    home_dir: &str,
    query: &str,
    focused: Option<&FocusedWindowContext>,
    show_telemetry: bool,
    has_undo: bool,
    focused_app_id: Option<String>,
) -> Option<HarnessRouteResponse> {
    try_execute_decision_pipeline(
        t0,
        home_dir,
        query,
        None,
        focused,
        show_telemetry,
        has_undo,
        focused_app_id,
    )
}

/// Executes a resolved [`DecisionPlan`] sequentially while propagating monitor selections
/// for pronominal complements (`"beide anderen"`).
#[allow(clippy::too_many_arguments)]
pub fn try_execute_decision_pipeline(
    t0: Instant,
    home_dir: &str,
    query: &str,
    semantic_signal: Option<&IntentSignal>,
    focused: Option<&FocusedWindowContext>,
    show_telemetry: bool,
    has_undo: bool,
    focused_app_id: Option<String>,
) -> Option<HarnessRouteResponse> {
    let plan = plan_decision_pipeline(home_dir, query, semantic_signal)?;
    let mut outputs: Vec<String> = Vec::with_capacity(plan.steps.len());
    let mut selected_monitors: Vec<String> = Vec::new();

    for step in &plan.steps {
        match step {
            DecisionStep::Brightness { clause } => {
                let (msg, ports) =
                    studio::execute_brightness_with_context(home_dir, clause, &selected_monitors)?;
                for port in ports {
                    if port != "all" && !selected_monitors.contains(&port) {
                        selected_monitors.push(port);
                    }
                }
                outputs.push(msg);
            }
            DecisionStep::StudioMedia { clause } => {
                let msg = studio::execute_studio_media(home_dir, clause).ok()?;
                outputs.push(msg);
            }
            DecisionStep::Clock(intent) => {
                let msg = clock_app::execute_clock_app_intent(home_dir, intent).ok()?;
                outputs.push(msg);
            }
            DecisionStep::Scene(intent) => {
                let msg = scenes::execute_scene_intent(home_dir, intent).ok()?;
                outputs.push(msg);
            }
            DecisionStep::Connectivity(intent) => {
                let msg = connectivity::execute_connectivity_intent(home_dir, intent).ok()?;
                outputs.push(msg);
            }
            DecisionStep::TimeTracker(intent) => {
                let msg = time_tracker::execute_time_tracker_intent(home_dir, intent).ok()?;
                outputs.push(msg);
            }
            DecisionStep::UnitCalc(intent) => {
                let msg = unit_calc::execute_unit_calc_intent(intent).ok()?;
                outputs.push(msg);
            }
            DecisionStep::CalendarWeb(intent) => {
                let msg =
                    calendar_web::execute_calendar_web_intent(home_dir, intent, query).ok()?;
                outputs.push(msg);
            }
            DecisionStep::MediaPlayback(verb) => {
                let msg = apps::execute_media_control(verb).ok()?;
                outputs.push(msg);
            }
            DecisionStep::DisplayPowerOff => {
                let spec = vector_os::find_spec("niri.power_off_monitors")?;
                let msg = vector_os::execute_vector_os_action(spec, focused).ok()?;
                outputs.push(msg);
            }
            DecisionStep::VectorOs(id) => {
                let spec = vector_os::find_spec(id)?;
                let msg = vector_os::execute_vector_os_action(spec, focused).ok()?;
                outputs.push(msg);
            }
        }
    }

    if outputs.is_empty() {
        return None;
    }

    let stage_name = if plan.is_multi_clause {
        "Stufe 1: Decision-Pipeline (Multi-Aktion, 0 LLM-Tokens)"
    } else {
        "Stufe 1: Decision-Pipeline (0 LLM-Tokens)"
    };

    Some(finalize_response(
        t0,
        1,
        stage_name,
        show_telemetry,
        "agent_response",
        outputs.join("\n"),
        Vec::new(),
        Vec::new(),
        None,
        None,
        has_undo,
        focused_app_id,
    ))
}

#[cfg(test)]
mod tests;
