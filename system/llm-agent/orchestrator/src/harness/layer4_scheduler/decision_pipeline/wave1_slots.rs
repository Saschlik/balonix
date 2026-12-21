//! ADR-0020 Wave-1 typed slot parsers: Studio/Monitors, Balonix Clock & Workspace Scenes.

use super::DecisionStep;
use crate::harness::layer6_talents::clock_app::{self, ClockAppIntent};
use crate::harness::layer6_talents::scenes::{self, SceneIntent};
use crate::harness::layer6_talents::schedule;
use crate::harness::layer6_talents::studio;

fn has_brightness_keyword(q_lower: &str) -> bool {
    q_lower.contains("helligkeit")
        || q_lower.contains("brightness")
        || q_lower.contains("dimm")
        || q_lower.contains("heller")
        || q_lower.contains("dunkler")
}

fn has_monitor_or_complement_cue(q_lower: &str) -> bool {
    let words: Vec<&str> = q_lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    words.iter().any(|&w| {
        w.starts_with("monitor")
            || w.starts_with("bildschirm")
            || w.starts_with("display")
            || w.starts_with("screen")
            || w.starts_with("link")
            || w.starts_with("recht")
            || matches!(
                w,
                "left"
                    | "right"
                    | "portrait"
                    | "landscape"
                    | "hochkant"
                    | "querformat"
                    | "andere"
                    | "anderen"
                    | "übrige"
                    | "übrigen"
                    | "uebrige"
                    | "uebrigen"
                    | "rest"
                    | "restliche"
                    | "restlichen"
                    | "other"
                    | "others"
                    | "remaining"
            )
    })
}

pub(super) fn infer_shared_brightness_context(clauses: &[String]) -> bool {
    clauses.iter().any(|c| {
        let low = c.to_lowercase();
        has_brightness_keyword(&low)
    })
}

fn clause_has_percent_or_brightness_dir(q_lower: &str) -> bool {
    q_lower.contains('%')
        || q_lower.contains("prozent")
        || q_lower.contains("percent")
        || q_lower.contains("heller")
        || q_lower.contains("dunkler")
        || q_lower.contains("dimm")
}

fn has_non_clock_schedule_cue(q_lower: &str) -> bool {
    if q_lower.contains("täglich")
        || q_lower.contains("jeden tag")
        || q_lower.contains("zeitplan")
        || q_lower.starts_with("schedule ")
    {
        return true;
    }
    let has_clock_noun = q_lower.contains("timer")
        || q_lower.contains("countdown")
        || q_lower.contains("wecker")
        || q_lower.contains("alarm")
        || q_lower.contains("stoppuhr");
    !has_clock_noun && schedule::has_temporal_schedule_cue(q_lower)
}

fn clean_clock_label(tokens: &[&str], skip_indices: &[usize]) -> String {
    const LABEL_STOPWORDS: &[&str] = &[
        "stelle",
        "stell",
        "starte",
        "mach",
        "mache",
        "setze",
        "set",
        "start",
        "einen",
        "eine",
        "ein",
        "den",
        "der",
        "die",
        "das",
        "timer",
        "countdown",
        "wecker",
        "alarm",
        "auf",
        "für",
        "fuer",
        "for",
        "mit",
        "namens",
        "name",
        "titel",
        "bitte",
        "mal",
        "um",
        "und",
        "a",
        "an",
        "the",
    ];
    let kept: Vec<&str> = tokens
        .iter()
        .enumerate()
        .filter(|(idx, tok)| {
            if skip_indices.contains(idx) {
                return false;
            }
            let low = tok
                .trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
                .to_lowercase();
            !low.is_empty() && !LABEL_STOPWORDS.contains(&low.as_str())
        })
        .map(|(_, tok)| {
            tok.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_' && c != ':')
        })
        .filter(|t| !t.is_empty())
        .collect();
    kept.join(" ")
}

pub(super) fn parse_clock_clause(
    clause: &str,
    decision_favors_clock: bool,
) -> Option<ClockAppIntent> {
    let q_low = clause.trim().to_lowercase();
    if q_low.is_empty() || has_non_clock_schedule_cue(&q_low) {
        return None;
    }

    let words: Vec<&str> = q_low
        .split(|c: char| !c.is_alphanumeric() && c != ':')
        .filter(|w| !w.is_empty())
        .collect();

    let has_timer_cue = words
        .iter()
        .any(|&w| matches!(w, "timer" | "countdown" | "pomodoro"));
    let has_alarm_cue = words.iter().any(|&w| matches!(w, "wecker" | "alarm"));
    let has_app_cue = words
        .iter()
        .any(|&w| matches!(w, "uhr" | "clock" | "stoppuhr" | "stopwatch" | "weltuhr"));

    if !has_timer_cue && !has_alarm_cue && !has_app_cue && !decision_favors_clock {
        return None;
    }

    let has_cancel = words.iter().any(|&w| {
        matches!(
            w,
            "abbrechen"
                | "abbruch"
                | "stop"
                | "stopp"
                | "stoppe"
                | "stoppen"
                | "beende"
                | "beenden"
                | "cancel"
                | "lösch"
        ) || w.starts_with("lösch")
    });
    let has_off_cue = words
        .iter()
        .any(|&w| matches!(w, "aus" | "ausschalten" | "ausmachen" | "off"));
    let has_digits = q_low.chars().any(|c| c.is_ascii_digit());

    let orig_tokens: Vec<&str> = clause.split_whitespace().collect();
    let parse_hh_mm_flexible = |tok: &str| -> Option<(u8, u8)> {
        clock_app::parse_hh_mm(tok).or_else(|| {
            // Punkt-Uhrzeiten: "7.30" / "07.30" (aber nicht "7.3" oder "12.03.2024").
            let t = tok.trim_matches(|c: char| !c.is_ascii_digit() && c != '.');
            let (h, m) = t.split_once('.')?;
            if h.is_empty() || h.len() > 2 || m.len() != 2 {
                return None;
            }
            let (h, m) = (h.parse::<u8>().ok()?, m.parse::<u8>().ok()?);
            (h < 24 && m < 60).then_some((h, m))
        })
    };

    // Wecker ausschalten/löschen ("wecker aus", "alarm löschen 07:30", "wecker alle aus")
    if has_alarm_cue && (has_cancel || has_off_cue) {
        let target = orig_tokens
            .iter()
            .find_map(|tok| parse_hh_mm_flexible(tok))
            .map(|(h, m)| format!("{:02}:{:02}", h, m))
            .or_else(|| {
                words
                    .iter()
                    .any(|&w| matches!(w, "alle" | "all"))
                    .then(|| "alle".to_string())
            });
        // Explizit genanntes, aber unparsbares Ziel ("wecker 25:00 aus") darf NIE
        // stillschweigend zu "alle Wecker" werden - lieber an den LLM eskalieren.
        if target.is_none() && has_digits {
            return None;
        }
        let remove = words.iter().any(|&w| {
            matches!(
                w,
                "lösch" | "löschen" | "delete" | "entfern" | "entfernen" | "clear"
            ) || w.starts_with("lösch")
        });
        return Some(ClockAppIntent::CancelAlarm { target, remove });
    }

    if (has_cancel && (has_timer_cue || decision_favors_clock))
        || (has_timer_cue && has_off_cue && !has_digits)
    {
        return Some(ClockAppIntent::CancelTimer { target: None });
    }

    // 1. Alarm (`HH:MM`)
    if has_alarm_cue || decision_favors_clock {
        for (idx, tok) in orig_tokens.iter().enumerate() {
            if let Some((hour, minute)) = clock_app::parse_hh_mm(tok) {
                let label = clean_clock_label(&orig_tokens, &[idx]);
                return Some(ClockAppIntent::AddAlarm {
                    hour,
                    minute,
                    label,
                });
            }
        }
    }

    // 2. Timer (`10m`, `25 Minuten`, `1h 30m`) — never mistake `%` values for minutes
    if has_timer_cue || decision_favors_clock {
        for (idx, tok) in orig_tokens.iter().enumerate() {
            if tok.contains('%') {
                continue;
            }
            let next_is_pct = orig_tokens
                .get(idx + 1)
                .map(|n| {
                    let nl = n
                        .trim_matches(|c: char| !c.is_alphanumeric())
                        .to_lowercase();
                    matches!(nl.as_str(), "prozent" | "percent")
                })
                .unwrap_or(false);
            if next_is_pct {
                continue;
            }
            let first_char_digit = tok.chars().next().is_some_and(|c| c.is_ascii_digit());
            if !first_char_digit {
                continue;
            }

            let tail = orig_tokens[idx..].join(" ");
            if let Some((duration_secs, trailing)) = clock_app::parse_duration_tokens(&tail) {
                let tok_low = tok.to_lowercase();
                let tok_has_unit = tok_low.chars().any(|c| c.is_alphabetic());
                let next_has_unit = orig_tokens.get(idx + 1).is_some_and(|n| {
                    matches!(
                        n.trim_end_matches('.').to_lowercase().as_str(),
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
                            | "h"
                            | "std"
                            | "hr"
                            | "stunde"
                            | "stunden"
                            | "hour"
                            | "hours"
                    )
                });
                if !has_timer_cue && !tok_has_unit && !next_has_unit {
                    continue;
                }

                let mut skip: Vec<usize> = Vec::new();
                let before_count = orig_tokens[..idx].len();
                let consumed_approx = orig_tokens[idx..]
                    .len()
                    .saturating_sub(trailing.split_whitespace().count());
                for j in before_count..(before_count + consumed_approx) {
                    skip.push(j);
                }
                let label = clean_clock_label(&orig_tokens, &skip);
                return Some(ClockAppIntent::StartTimer {
                    duration_secs,
                    label,
                });
            }
        }
    }

    // 3. Status or Open App
    if (has_timer_cue || has_alarm_cue || has_app_cue)
        && words
            .iter()
            .any(|&w| matches!(w, "status" | "liste" | "laufend" | "aktive" | "aktiv"))
    {
        return Some(ClockAppIntent::Status);
    }

    if has_app_cue
        && words
            .iter()
            .any(|&w| matches!(w, "öffne" | "oeffne" | "open" | "zeig" | "zeige" | "starte"))
    {
        let tab = words.iter().find_map(|w| clock_app::sanitize_tab(w));
        return Some(ClockAppIntent::OpenApp { tab });
    }

    None
}

fn matches_scene_token(words: &[&str], candidate_key: &str) -> bool {
    let key = candidate_key.trim().to_lowercase();
    if key.is_empty() {
        return false;
    }
    words.iter().any(|&w| {
        w == key
            || w == format!("{}szene", key)
            || w == format!("{}modus", key)
            || w == format!("{}mode", key)
            || w.starts_with(&format!("{}-", key))
    })
}

pub(super) fn parse_scene_clause(
    home_dir: &str,
    clause: &str,
    decision_favors_scene: bool,
) -> Option<SceneIntent> {
    let q_low = clause.trim().to_lowercase();
    if q_low.is_empty() || schedule::has_temporal_schedule_cue(&q_low) {
        return None;
    }

    let words: Vec<&str> = q_low
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
        .filter(|w| !w.is_empty())
        .collect();

    let has_scene_word = words
        .iter()
        .any(|&w| w == "szene" || w == "szenen" || w == "scene" || w == "scenes");
    let has_mode_cue = has_scene_word
        || words.iter().any(|&w| {
            w.ends_with("szene")
                || w.ends_with("modus")
                || w.ends_with("mode")
                || w == "modus"
                || w == "mode"
                || w == "feierabend"
                || w == "deepwork"
        });

    // Never hijack studio aesthetics ("nachtmodus", "dunkelmodus", "hellmodus", "ruhemodus")
    if !has_scene_word && studio::is_studio_reflex(&q_low, false) {
        return None;
    }

    if !has_mode_cue && !decision_favors_scene {
        return None;
    }

    let wants_disable = words.iter().any(|&w| {
        matches!(
            w,
            "aus"
                | "off"
                | "ausschalten"
                | "ausmachen"
                | "deaktivier"
                | "deaktivieren"
                | "beenden"
                | "stop"
                | "stoppen"
        )
    });

    if words.iter().any(|&w| {
        matches!(
            w,
            "speicher"
                | "speichern"
                | "save"
                | "erstell"
                | "erstellen"
                | "create"
                | "anlegen"
                | "lösch"
                | "löschen"
                | "delete"
                | "entfernen"
        )
    }) {
        return None;
    }

    if has_scene_word
        && words
            .iter()
            .any(|&w| matches!(w, "liste" | "list" | "auflisten" | "alle" | "status"))
    {
        return Some(SceneIntent::List);
    }

    if wants_disable {
        let explicit_disable_target = has_scene_word
            || words.iter().any(|&w| {
                matches!(
                    w,
                    "design" | "focus" | "fokus" | "deepwork" | "feierabend" | "chill" | "meeting"
                )
            })
            || scenes::load_custom_scenes(home_dir).iter().any(|custom| {
                matches_scene_token(&words, &custom.id)
                    || matches_scene_token(&words, &custom.label_de)
            });
        return if explicit_disable_target {
            Some(SceneIntent::Run {
                name: "normal".to_string(),
            })
        } else {
            None
        };
    }

    for custom in scenes::load_custom_scenes(home_dir) {
        if matches_scene_token(&words, &custom.id) || matches_scene_token(&words, &custom.label_de)
        {
            return Some(SceneIntent::Run { name: custom.id });
        }
    }

    for (spec, aliases) in scenes::builtin_scenes() {
        let mut matched =
            matches_scene_token(&words, &spec.id) || matches_scene_token(&words, &spec.label_de);
        if !matched {
            for &alias in aliases {
                if alias == "aus" && !has_scene_word {
                    continue;
                }
                if matches_scene_token(&words, alias) {
                    matched = true;
                    break;
                }
            }
        }
        if matched {
            return Some(SceneIntent::Run { name: spec.id });
        }
    }

    None
}

pub(super) fn parse_studio_clause(clause: &str, shared_brightness: bool) -> Option<DecisionStep> {
    let q_low = clause.trim().to_lowercase();
    if q_low.is_empty() || schedule::has_temporal_schedule_cue(&q_low) {
        return None;
    }

    let explicit_brightness = has_brightness_keyword(&q_low);
    let inherited_brightness = shared_brightness
        && has_monitor_or_complement_cue(&q_low)
        && clause_has_percent_or_brightness_dir(&q_low);

    if (explicit_brightness || inherited_brightness)
        && studio::parse_brightness_command(&q_low, &[]).is_some()
    {
        return Some(DecisionStep::Brightness {
            clause: clause.trim().to_string(),
        });
    }

    if studio::is_studio_reflex(&q_low, false) {
        return Some(DecisionStep::StudioMedia {
            clause: clause.trim().to_string(),
        });
    }

    None
}
