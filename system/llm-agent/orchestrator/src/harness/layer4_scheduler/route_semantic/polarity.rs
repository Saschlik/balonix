//! Structural polarity, direction & read-only/mutating consistency gates (ADR-0015 R2).
//!
//! Uses only closed grammatical classes (on/off, left/right, next/prev, wider/narrower,
//! mutating imperative verbs) to reject semantically close but opposite-intent `vector_os`
//! matches (e.g. antonym collapse `fullscreen_on` <-> `fullscreen_off` or read-only status
//! tools hijacking mutating/search requests).

use crate::harness::layer6_talents::vector_os::VectorOsSpec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ExplicitDirection {
    Left,
    Right,
    Next,
    Prev,
    Wider,
    Narrower,
}

fn words_of(q_lower: &str) -> Vec<&str> {
    q_lower
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
        .filter(|w| !w.is_empty())
        .collect()
}

/// Returns `Some(true)` for explicit enable/on polarity, `Some(false)` for explicit
/// disable/off polarity, and `None` when absent or ambiguous (both appear).
pub(super) fn detect_explicit_polarity(q_lower: &str) -> Option<bool> {
    let words = words_of(q_lower);
    let has_on = words.iter().any(|&w| {
        matches!(
            w,
            "an" | "ein"
                | "einschalten"
                | "anschalten"
                | "anmachen"
                | "aktiviere"
                | "aktivieren"
                | "öffne"
                | "oeffne"
                | "on"
                | "enable"
                | "activate"
                | "open"
                | "start"
                | "включи"
                | "включить"
                | "открой"
                | "открыть"
        )
    });
    let has_off = words.iter().any(|&w| {
        matches!(
            w,
            "aus"
                | "ausschalten"
                | "ausmachen"
                | "abschalten"
                | "deaktiviere"
                | "deaktivieren"
                | "beende"
                | "beenden"
                | "schließen"
                | "schliessen"
                | "off"
                | "disable"
                | "deactivate"
                | "close"
                | "stop"
                | "выключи"
                | "выключить"
                | "закрой"
                | "закрыть"
        )
    });
    match (has_on, has_off) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// Returns an explicit directional particle when exactly one direction pole is present.
pub(super) fn detect_explicit_direction(q_lower: &str) -> Option<ExplicitDirection> {
    let words = words_of(q_lower);
    let has = |set: &[&str]| words.iter().any(|w| set.contains(w));

    let lr = (
        has(&["links", "left", "влево", "левый"]),
        has(&["rechts", "right", "вправо", "правый"]),
    );
    match lr {
        (true, false) => return Some(ExplicitDirection::Left),
        (false, true) => return Some(ExplicitDirection::Right),
        _ => {}
    }

    let np = (
        has(&[
            "nächster",
            "nächste",
            "nächstes",
            "next",
            "weiter",
            "skip",
            "следующий",
        ]),
        has(&[
            "vorheriger",
            "vorherige",
            "vorheriges",
            "zurück",
            "zurueck",
            "prev",
            "previous",
            "предыдущий",
        ]),
    );
    match np {
        (true, false) => return Some(ExplicitDirection::Next),
        (false, true) => return Some(ExplicitDirection::Prev),
        _ => {}
    }

    let wn = (
        has(&["breiter", "wider", "größer", "groesser", "шире"]),
        has(&["schmaler", "schmäler", "narrower", "kleiner", "уже"]),
    );
    match wn {
        (true, false) => Some(ExplicitDirection::Wider),
        (false, true) => Some(ExplicitDirection::Narrower),
        _ => None,
    }
}

/// Closed-class imperative verbs (DE/EN/RU) indicating the user is asking to mutate,
/// open, switch, or search — never satisfied by a read-only status/telemetry tool.
pub(super) fn has_mutating_or_search_imperative(q_lower: &str) -> bool {
    words_of(q_lower).iter().any(|&w| {
        matches!(
            w,
            "stell"
                | "stelle"
                | "setz"
                | "setze"
                | "mach"
                | "mache"
                | "änder"
                | "aender"
                | "ändere"
                | "aendere"
                | "schalt"
                | "schalte"
                | "öffne"
                | "oeffne"
                | "finde"
                | "suche"
                | "dimm"
                | "dimme"
                | "erhöh"
                | "erhöhe"
                | "senk"
                | "senke"
                | "set"
                | "change"
                | "make"
                | "turn"
                | "open"
                | "toggle"
                | "adjust"
                | "increase"
                | "decrease"
                | "dim"
                | "find"
                | "search"
                | "поставь"
                | "измени"
                | "сделай"
                | "открой"
                | "включи"
                | "выключи"
                | "найди"
        )
    })
}

/// Ensures a `vector_os` candidate does not contradict explicit grammatical polarity,
/// direction, or read-only/mutating intent.
pub(super) fn spec_compatible_with_intent(
    spec: &VectorOsSpec,
    q_lower: &str,
    has_numeric_param: bool,
    is_question: bool,
) -> bool {
    if spec.is_readonly
        && !is_question
        && (has_numeric_param || has_mutating_or_search_imperative(q_lower))
    {
        return false;
    }

    if let Some(wants_on) = detect_explicit_polarity(q_lower) {
        if wants_on && spec.id.ends_with("_off") {
            return false;
        }
        if !wants_on && spec.id.ends_with("_on") {
            return false;
        }
    }

    if let Some(dir) = detect_explicit_direction(q_lower) {
        let contradicts = match dir {
            ExplicitDirection::Left => spec.id.ends_with("_right"),
            ExplicitDirection::Right => spec.id.ends_with("_left"),
            ExplicitDirection::Next => {
                spec.id.ends_with("_prev") || spec.id.ends_with(".prev_track")
            }
            ExplicitDirection::Prev => {
                spec.id.ends_with("_next") || spec.id.ends_with(".next_track")
            }
            ExplicitDirection::Wider => spec.id.ends_with("_narrower"),
            ExplicitDirection::Narrower => spec.id.ends_with("_wider"),
        };
        if contradicts {
            return false;
        }
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::layer6_talents::vector_os;

    #[test]
    fn rejects_antonym_polarity_and_direction_flips() {
        let fs_off = vector_os::find_spec("niri.fullscreen_off").expect("fullscreen_off");
        let fs_on = vector_os::find_spec("niri.fullscreen_on").expect("fullscreen_on");
        assert!(!spec_compatible_with_intent(
            fs_off,
            "schalte vollbild ein",
            false,
            false
        ));
        assert!(spec_compatible_with_intent(
            fs_on,
            "schalte vollbild ein",
            false,
            false
        ));
        assert!(!spec_compatible_with_intent(
            fs_on,
            "fullscreen off",
            false,
            false
        ));

        let move_right = vector_os::find_spec("niri.move_column_right").expect("move_right");
        assert!(!spec_compatible_with_intent(
            move_right,
            "spalte nach links verschieben",
            false,
            false
        ));
        let next = vector_os::find_spec("media.next_track").expect("media.next_track");
        assert!(!spec_compatible_with_intent(
            next,
            "previous track",
            false,
            false
        ));
    }

    #[test]
    fn readonly_specs_never_hijack_mutating_open_or_search_imperatives() {
        let b_status =
            vector_os::find_spec("display.brightness_status").expect("brightness_status");
        assert!(!spec_compatible_with_intent(
            b_status,
            "set display brightness to 50%",
            true,
            false
        ));
        assert!(!spec_compatible_with_intent(
            b_status,
            "finde die rechnung für den monitor",
            false,
            false
        ));
        assert!(spec_compatible_with_intent(
            b_status,
            "wie hell sind die monitore?",
            false,
            true
        ));

        let list_win = vector_os::find_spec("wayland.list_windows").expect("list_windows");
        assert!(!spec_compatible_with_intent(
            list_win,
            "открой обзор окон",
            false,
            false
        ));
        assert!(spec_compatible_with_intent(
            list_win,
            "welche fenster sind offen?",
            false,
            true
        ));
    }
}
